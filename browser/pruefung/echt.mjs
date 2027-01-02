// Spielt die Erweiterung mit dem echten Cardfold durch: echtes Native Messaging, echte Rückfragefenster. Nur für
// GitHub (.github/workflows/pc.yml, Aufträge „erweiterung“ und „windows-setup“): Das Programm startet das installierte
// Cardfold mit einem Testtresor, auch mehrmals mit anderen Einstellungen; unter Linux in Xvfb, unter Windows auf dem
// Bildschirm des Wegwerf-Rechners (CARDFOLD_EXE, CARDFOLD_SETUP, KEEPASSXC_CLI nennen dort die Programme).
//   node browser/pruefung/echt.mjs firefox|chromium <Arbeitsordner> <Testtresor.kdbx> <Browser> [chromedriver]
import { execFileSync, spawn } from "node:child_process";
import { createHmac } from "node:crypto";
import { openSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { PORT, SEITE, ANBIETER } from "./seiten.mjs";
import { buehne, warte } from "./buehne.mjs";

const WINDOWS = process.platform === "win32";
if (!(WINDOWS || process.platform === "linux") || !process.env.GITHUB_ACTIONS) { console.log("Nur auf GitHub: Auf einem Rechner mit eigenem Cardfold ginge der Lauf an dessen Tresor."); process.exit(2); }
const [art, arbeit, tresor, ...programme] = process.argv.slice(2);
const A = resolve(arbeit), PASSWORT = "nur-zum-testen-1";

// ---- Cardfold-Fenster ----
const [BREIT, HOCH] = WINDOWS ? [980, 660] : [1280, 860], PRIMAER = [0x00, 0x69, 0x6e];
const HILFE = join(A, "bildschirm.exe"), schirm = (...a) => execFileSync(HILFE, [String(cardfold?.pid ?? 0), ...a.map(String)], { maxBuffer: 1 << 26 });
/// Bildpunkte des Fensters (RGB); ohne sichtbares Fenster ist alles schwarz.
function punkte() {
  if (!WINDOWS) return execFileSync("import", ["-window", "root", "-depth", "8", "rgb:-"], { maxBuffer: 1 << 26 });
  const b = schirm("bild");
  if (!b.length) return Buffer.alloc(BREIT * HOCH * 3);
  if (b.readInt32LE(0) !== BREIT || b.readInt32LE(4) !== HOCH) throw new Error(`Cardfold-Fenster innen ${b.readInt32LE(0)} x ${b.readInt32LE(4)} statt ${BREIT} x ${HOCH}`);
  return b.subarray(8);
}
const maus = (x, y) => { if (WINDOWS) { try { schirm("maus", x, y); } catch { /* gerade kein Fenster */ } } else execFileSync("xdotool", ["mousemove", x, y]); };
const mausklick = (x, y) => WINDOWS ? schirm("klick", x, y) : execFileSync("xdotool", ["mousemove", x, y, "sleep", "0.3", "click", "1"]);
const hell = (p, x, y) => { const i = (y * BREIT + x) * 3; return p[i] + p[i + 1] + p[i + 2]; };
const RAND = [[3, 400], [640, 3], [BREIT - 4, 400], [640, HOCH - 4], [3, 3], [BREIT - 4, HOCH - 4]];
function foto(name) {
  const d = join(A, `cardfold ${String(++bilder).padStart(2, "0")} ${name}.png`);
  WINDOWS ? schirm("foto", d) : execFileSync("import", ["-window", "root", d]);
}
let bilder = 0, ruhig, cardfold = null, gestartet = 0;
const fehler = openSync(join(A, "cardfold.txt"), "a");
/// Cardfold (neu) starten, mit offenem Testtresor; der Browser läuft dabei weiter. `leerlauf` = Sperre nach Sekunden ohne
/// Eingabe, `danach` = Browser-Zugang nach dem Sperren (0 endet sofort, 2 bleibt bis zum Beenden).
async function starte(leerlauf, danach) {
  await beende();
  writeFileSync(join(WINDOWS ? process.env.APPDATA : `${process.env.HOME}/.config`, "Cardfold/einstellungen.json"), JSON.stringify({ "ui.locale": "de", "ui.theme": 1, "browser.enabled": true, "browser.afterLock": danach, "browser.afterLockShown": true,
    "reminder.enabled": false, "lock.idleDesktopSeconds": leerlauf, "lock.backgroundDesktopSeconds": 7200 }));
  if (!WINDOWS) maus(6, HOCH - 6);
  cardfold = spawn(process.env.CARDFOLD_EXE ?? "Cardfold", [], { stdio: ["ignore", "ignore", fehler], env: { ...process.env, CARDFOLD_OPEN: resolve(tresor), CARDFOLD_PW: PASSWORT, CARDFOLD_POS: `0,0,${BREIT},${HOCH}` } });
  gestartet = Date.now();
  await warte(12000); if (WINDOWS) { maus(6, HOCH - 6); punkte(); await warte(500); } foto(`Start, Sperre nach ${leerlauf} s`);
  ruhig = punkte();
  if (RAND.filter(([x, y]) => hell(ruhig, x, y) > 300).length < 4) throw new Error("Cardfold-Fenster nicht zu sehen");
}
async function beende() {
  if (!cardfold) return;
  const weg = new Promise(r => cardfold.once("exit", r));
  if (cardfold.exitCode === null && cardfold.signalCode === null) { cardfold.kill(); await weg; }
  cardfold = null;
}
/// Anteil der Bildpunkte, die sich seit dem offenen Tresor geändert haben
const geaendert = () => { const p = punkte(); let n = 0; for (let i = 0; i < p.length; i += 3) if (Math.abs(p[i] - ruhig[i]) + Math.abs(p[i + 1] - ruhig[i + 1]) + Math.abs(p[i + 2] - ruhig[i + 2]) > 30) n++; return n / (p.length / 3); };
async function gesperrt(leerlauf, name) {
  await warte(Math.max(0, gestartet + (leerlauf + 14) * 1000 - Date.now())); foto(name);
  ist(`${name}: Cardfold zeigt den Tresor nicht mehr`, geaendert() > 0.02, true);
}
/// Hauptpasswort auf der Entsperrseite eintippen; ohne Fensterverwalter bekommt das Fenster den Fokus von hier.
async function entsperre(name) {
  foto(name);
  if (WINDOWS) { schirm("tippe", PASSWORT); foto(`${name}, Passwort getippt`); schirm("tippe", "\n"); } else {
    const f = execFileSync("xdotool", ["search", "--onlyvisible", "--name", "Cardfold"], { encoding: "utf8" }).trim().split("\n").at(-1);
    execFileSync("xdotool", ["windowfocus", f, "sleep", "0.5", "type", "--delay", "60", PASSWORT]);
    foto(`${name}, Passwort getippt`);
    execFileSync("xdotool", ["key", "Return"]);
  }
  eingaben.push(Date.now());
  await warte(5000); foto(`${name}, danach`);
}
/// Eine Rückfrage dunkelt das übrige Fenster ab; dann trägt nur noch ihr Bestätigungsknopf die Hauptfarbe.
function knopf() {
  const p = punkte();
  if (RAND.filter(([x, y]) => hell(p, x, y) < hell(ruhig, x, y) * 0.75).length < 4) return null;
  let x0 = BREIT, x1 = 0, y0 = HOCH, y1 = 0;
  for (let y = 0; y < HOCH; y++) for (let x = 0, n = 0; x < BREIT; x++) {
    const i = (y * BREIT + x) * 3;
    n = PRIMAER.every((w, k) => Math.abs(p[i + k] - w) < 3) ? n + 1 : 0;
    if (n >= 20) { x0 = Math.min(x0, x - n + 1); x1 = Math.max(x1, x); y0 = Math.min(y0, y); y1 = Math.max(y1, y); }
  }
  return x1 ? [Math.round((x0 + x1) / 2), Math.round((y0 + y1) / 2)] : null;
}
/// Wartet auf die Rückfrage, fotografiert sie und bestätigt (oder bricht mit einem Klick daneben ab) → kam sie?
async function rueckfrage(name, ja = true) {
  let k = null;
  for (let i = 0; i < 25 && !k; i++) { await warte(300); k = knopf(); }
  foto(name);
  if (!k) return false;
  const [x, y] = ja ? k : [6, HOCH - 6];
  eingaben.push(Date.now() + 300);
  mausklick(x, y); await warte(300); maus(6, HOCH - 6); // unter dem Zeiger hätte der nächste Knopf eine andere Farbe
  await warte(1200);
  return true;
}
/// Kommt innerhalb von zwei Sekunden keine Rückfrage?
const keineFrage = async () => { await warte(2000); return knopf() === null; };

/// Stand des Tresors auf der Platte, gelesen von KeePassXC
function gespeichert() {
  const xml = execFileSync(process.env.KEEPASSXC_CLI ?? "keepassxc-cli", ["export", "-q", "-f", "xml", tresor], { input: `${PASSWORT}\n`, encoding: "utf8" }).replace(/<History>.*?<\/History>/gs, "");
  const klar = t => t.replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&quot;/g, '"').replace(/&apos;/g, "'").replace(/&amp;/g, "&");
  return [...xml.matchAll(/<Entry>.*?<\/Entry>/gs)].map(([e]) => Object.fromEntries([...e.matchAll(/<Key>(.*?)<\/Key>\s*<Value[^>]*?(?:\/>|>(.*?)<\/Value>)/gs)].map(m => [m[1], klar(m[2] ?? "")])));
}
/// Zwei-Faktor-Code des Beispielkontos, mit Nachbarn für den Wechsel während des Laufs
const codes = () => [-1, 0, 1].map(d => {
  const z = Buffer.alloc(8); z.writeUInt32BE(Math.floor(Date.now() / 30000) + d, 4);
  const h = createHmac("sha1", Buffer.from("Hello!\xde\xad\xbe\xef", "latin1")).update(z).digest(), o = h[19] & 15;
  return String((h.readUInt32BE(o) & 0x7fffffff) % 1e6).padStart(6, "0");
});

// ---- Dauer jeder Anfrage an Cardfold, gemessen am Port der Erweiterung ----
const dauern = [], eingaben = []; // eingaben: Zeitpunkte, zu denen der Test eine Rückfrage bestätigt oder entsperrt hat
function anfrage(q, r) {
  if (q.url !== "/dauer") return false;
  let b = ""; q.on("data", d => { b += d; }); q.on("end", () => { r.end(); dauern.push(JSON.parse(b)); });
  return true;
}
function hintergrund(q) {
  const echt = 'api.runtime.connectNative("de.physikalis.cardfold")';
  if (!q.includes(echt)) throw new Error("Aufruf des Native Messaging nicht gefunden");
  return q.replace(echt, "gemessen()") + `
function gemessen() {
  const p = (globalThis.browser ?? chrome).runtime.connectNative("de.physikalis.cardfold"), los = [], sende = p.postMessage.bind(p);
  p.onMessage.addListener(m => { const i = los.findIndex(l => l.aktion === m.action); if (i >= 0) { const [l] = los.splice(i, 1); fetch("${SEITE}/dauer", { method: "POST", body: JSON.stringify({ aktion: l.aktion, ab: l.ab, ms: Date.now() - l.ab }) }); } });
  return { onMessage: p.onMessage, onDisconnect: p.onDisconnect, postMessage: m => { los.push({ aktion: m.action, ab: Date.now() }); sende(m); } };
}
`;
}

const { bereit, bestaetige, gehe, geheZu, kinder, klick, taste, tippeIn, js, werte, symbole, menue, leiste, bild, waehle, imFenster, imSuchfenster, ist, spiele, ende } =
  await buehne({ art, programme, arbeit, frist: 1000000, anfrage, hintergrund });
const KARTE = "4111111111111111";
let erzeugt = "";

const F = {
  async verbinden() {
    await gehe("anmeldung", 2500); await bereit();
    ist("Symbole da", (await symbole()).length, 2);
    await waehle(1, undefined, "vor dem Verbinden"); ist("Rückfrage „Browser verbinden?“, abgelehnt", await rueckfrage("verbinden abgelehnt", false), true);
    await gehe("anmeldung", 2000); await waehle(1); ist("Rückfrage „Browser verbinden?“, bestätigt", await rueckfrage("verbinden"), true);
    await warte(1500);
  },
  async anmeldung() {
    await gehe("anmeldung", 2000); ist("nichts ohne Klick", await werte(), "|");
    await waehle(0, undefined, "anmeldung"); await warte(800); ist("Benutzer und Passwort", await werte(), "erika|geheim-1");
  },
  async code() {
    for (const k of ["netcup", "kaestchen"]) {
      await gehe(k, 2000); await waehle(0, undefined, k);
      // Läuft der Code gleich ab, wartet Cardfold auf den nächsten.
      let w = ""; for (let i = 0; i < 20 && !w; i++) { await warte(500); w = (await werte()).replaceAll("|", ""); }
      ist(`Zwei-Faktor-Code: ${k}`, codes().includes(w), true);
    }
  },
  async karten() {
    for (const [k, soll] of [["karte", `${KARTE}|08/29|123|ERIKA MUSTER`], ["auswahl", `${KARTE}|8|2029`], ["gruppen", "4111|1111|1111|1111|08|29|123"]]) {
      await gehe(k, 2000); await waehle(0, undefined, k); await warte(800); ist(`Kreditkarte: ${k}`, await werte(), soll);
    }
    // Passt das Menü nicht in den Rahmen, steht es mit einer Kopfzeile im Hauptfenster.
    for (const [b, oben] of [["bezahlen", false], ["bezahlenflach", true]]) {
      await gehe(b, 3000);
      const k = await kinder(), s = (await symbole(k[0]))[0];
      ist(`${b}: Symbol in allen drei Rahmen`, (await Promise.all(k.map(symbole))).map(l => l.length), [1, 1, 1]);
      await klick(s.x + 10, s.y + 10, k[0]); await warte(900); await bild(b);
      const m = oben ? await menue() : await menue(k[0]);
      ist(`${b}: Menü ${oben ? "im Hauptfenster" : "im Rahmen"}`, !!m, true);
      await klick(m.x + 60, m.y + (oben ? 50 : 22), oben ? undefined : k[0]); await warte(2000);
      ist(`${b}: Kreditkarte in drei fremden Rahmen (Zahlungsdienst), eine Auswahl`, await Promise.all(k.map(werte)), [KARTE, "08/29", "123"]);
    }
    await geheZu(`http://forum.example:${PORT}/karte`); ist("Karte nie auf http", (await symbole()).length, 0);
  },
  async heimnetz() {
    const R = `http://fritz.box:${PORT}/anmeldung`, O = `http://forum.example:${PORT}/anmeldung`;
    await geheZu(R, 2000); await waehle(0, undefined, "heimnetz", 1);
    ist("unverschlüsselt im eigenen Netz: Warnung", await rueckfrage("unverschlüsselt eigenes Netz"), true); ist("danach eingesetzt", await werte(), "admin|router-1");
    await geheZu(R, 2000); await waehle(0, undefined, "", 1); ist("beim zweiten Mal ohne Frage", [await keineFrage(), await werte()], [true, "admin|router-1"]);
    await geheZu(O, 2000); await waehle(0, undefined, "öffentlich", 1);
    ist("unverschlüsselt im Internet: abgelehnt", await rueckfrage("unverschlüsselt Internet", false), true); ist("nichts eingesetzt", await werte(), "|");
    for (const n of [1, 2]) {
      await geheZu(O, 2000); await waehle(0, undefined, "", 1);
      ist(`unverschlüsselt im Internet: Frage ${n}`, await rueckfrage(`unverschlüsselt Internet ${n}`), true); ist("danach eingesetzt", await werte(), "erika|forum-1");
    }
  },
  async neuesKonto() {
    await geheZu(`${ANBIETER}/konto`, 3000); const k = (await kinder())[0];
    // Mehrmals, damit ein Ausreißer auffällt: Nach dem Klick muss das Passwort sofort dastehen. Die Werte
    // einzeln lesen, denn das erzeugte Passwort kann „|“ enthalten.
    let w, lang = 0, ganz = true, striche = 0, getrennt = 0;
    for (let n = 0; n < 40; n++) {
      await js(`document.querySelectorAll("input").forEach(e => { e.value = ""; })`, k);
      const sy = (await symbole(k))[1]; await klick(sy.x + 10, sy.y + 10, k); await warte(700); if (!n) await bild("neues konto");
      const m = await menue(k), ab = Date.now(); await klick(m.x + 60, m.y + 74, k);
      do { w = JSON.parse(await js(`JSON.stringify([...document.querySelectorAll("input")].map(e => e.value))`, k)); } while (!w[3] && Date.now() - ab < 10000 && !await warte(20));
      const ms = Date.now() - ab, d = dauern.filter(d => d.ab >= ab - 50).map(d => `${d.aktion} ab ${d.ab - ab}: ${d.ms}`).join(", ");
      lang = Math.max(lang, ms); if (n < 3) console.log(`       Passwort erzeugt nach ${ms} ms (${d})`); await warte(300);
      const alt = w.join("|").split("|"); striche += w[3].includes("|"); getrennt += alt[3].length < 12 || alt[3] !== alt[4];
      if (w[3].length !== 20 || w[3] !== w[4]) console.log(`       Versuch ${n}: Längen ${w.map(x => x.length)}`);
      ganz = ganz && w[3].length >= 12 && w[3] === w[4] && !w.some((x, i) => x && i !== 3 && i !== 4);
    }
    erzeugt = w[3]; ist("erzeugtes Passwort steht nach höchstens einer Sekunde da", lang < 1000, true);
    console.log(`       40 Passwörter, längste Zeit ${lang} ms, mit „|“: ${striche}, beim Trennen an „|“ falsch gelesen: ${getrennt}`);
    ist("erzeugtes Passwort jedes Mal in beiden Feldern, sonst nichts eingetragen", ganz, true);
    await tippeIn("[name=appleId]", "neu@example.com", k); await tippeIn("button", "", k); await warte(3000); await bild("speichern");
    ist("Speicherfrage", await bestaetige(), true); await warte(2500);
    const e = gespeichert().find(e => e.UserName === "neu@example.com");
    ist("im Tresor gespeichert, mit der Adresse der Seite", [e?.Password === erzeugt && !!erzeugt, e?.URL], [true, ANBIETER]);
  },
  async andererEintrag() {
    await geheZu(`${ANBIETER}/konto`, 3000); const k = (await kinder())[0];
    // Zeilen: Anbieterkonto, neues Konto, Passwort erzeugen, Anderen Eintrag suchen
    await waehle(1, k, "anderer eintrag", 3);
    const r = await imSuchfenster(async () => {
      await imFenster("setze", "#suche", "vorab"); await warte(900); await imFenster("klick", "#treffer .eintrag");
      const f = await rueckfrage("andere Adresse"), w = await werte(k);
      await imFenster("klick", "#tun"); await warte(2500); return [f, w];
    });
    ist("Eintrag ohne Adresse: Rückfrage, dann eingesetzt", r, [true, "||vorab@example.com|vorab-1|vorab-1||"]);
    ist("Adresse im Tresor ergänzt", gespeichert().find(e => e.Title === "Vorab angelegt")?.URL, ANBIETER);
  },
  async aendern() {
    await gehe("aendern", 2000); await waehle(0); await warte(800); ist("neues Passwort bleibt leer", await werte(), "erika|geheim-1||");
    await tippeIn("[name=neu]", "neu-2"); await tippeIn("[name=neu2]", "neu-2"); await taste("\uE007"); await warte(3000); await bild("aendern");
    ist("Frage in der Seite", await bestaetige(), true); ist("Rückfrage in Cardfold", await rueckfrage("aktualisieren"), true); await warte(1500);
    ist("neues Passwort im Tresor", gespeichert().filter(e => e.Title === "Beispielkonto").map(e => e.Password), ["neu-2"]);
    await gehe("anmeldung", 2000); await waehle(0); await warte(800); ist("und auf der Seite", await werte(), "erika|neu-2");
  },
  // ---- Cardfold neu gestartet, dann gesperrt: Der Browser behält seinen Zugang ----
  async nachSperre() {
    await starte(20, 2); await gesperrt(20, "gesperrt, Browser weiter verbunden");
    await gehe("anmeldung", 2500); await waehle(0, undefined, "nach dem Sperren"); await warte(4000);
    ist("nach dem Sperren: Anmeldung ohne neues Verbinden, ohne Rückfrage", [await werte(), await keineFrage()], ["erika|neu-2", true]);
    await gehe("anmeldung", 2000); await tippeIn("[name=username]", "max"); await tippeIn("[name=password]", "ruhe-1"); await taste("\uE007"); await warte(3500); await bild("speichern nach dem Sperren");
    ist("nach dem Sperren: Speicherfrage", await bestaetige(), true); await warte(5000);
    ist("nach dem Sperren: neue Anmeldung in der Tresordatei", gespeichert().filter(e => e.UserName === "max").map(e => e.Password), ["ruhe-1"]);
    ist("dabei bleibt Cardfold gesperrt", geaendert() > 0.02, true);
  },
  async karteNachSperre() {
    await gehe("karte", 3000); await waehle(0, undefined, "karte nach dem Sperren"); await warte(5000);
    ist("nach dem Sperren: Karte nicht ohne Entsperren", await werte(), "|||");
    await entsperre("Karte verlangt Entsperren");
    ist("nach dem Entsperren geht das Ausfüllen von selbst weiter", await werte(), `${KARTE}|08/29|123|ERIKA MUSTER`);
  },
  async ganzGesperrt() {
    await starte(45, 0);
    // Zeilen: Beispielkonto, Anderen Eintrag suchen
    await gehe("netcup", 2500); await waehle(0, undefined, "", 1);
    const stand = await imSuchfenster(async () => {
      const l = [await imFenster("stand")];
      await gesperrt(45, "Browser mitgesperrt"); l.push(await imFenster("stand"));
      return l;
    });
    ist("„gleich mitsperren“: erst bereit, nach dem Sperren gesperrt", stand, ["bereit", "zu"]);
    await gehe("anmeldung", 2500); await waehle(0, undefined, "browser mitgesperrt"); await warte(1500);
    ist("gesperrt: nichts eingesetzt", await werte(), "|");
    await entsperre("Entsperren aus dem Browser"); await waehle(0); await warte(1500);
    ist("nach dem Entsperren ohne neues Verbinden", ["erika|neu-2", "max|ruhe-1"].includes(await werte()), true);
  },
  /// Die Verbindung reißt beim Speichern ab, einmal am Vermittler, einmal an Cardfold selbst.
  async abriss() {
    const melde_an = async (user, pass) => { await gehe("anmeldung", 2500); await tippeIn("[name=username]", user); await tippeIn("[name=password]", pass); await taste("\uE007"); await warte(3500); };
    const da = user => gespeichert().filter(e => e.UserName === user).map(e => e.Password);
    await starte(7200, 2);
    // Angehalten nimmt Cardfold die Anfrage an, führt sie aber erst danach aus: Die Antwort geht verloren, der Eintrag nicht.
    await melde_an("riss1", "riss-1"); cardfold.kill("SIGSTOP");
    ist("Abriss am Vermittler: Speicherfrage", await bestaetige(), true); await warte(800);
    execFileSync("pkill", ["-f", "cardfold-browser"]); await warte(800); cardfold.kill("SIGCONT"); await warte(8000); await bild("abriss vermittler");
    ist("Abriss am Vermittler: genau einmal gespeichert", da("riss1"), ["riss-1"]);
    await melde_an("riss2", "riss-2"); cardfold.kill("SIGSTOP");
    ist("Cardfold stürzt beim Speichern ab: Speicherfrage", await bestaetige(), true); await warte(800); cardfold.kill("SIGKILL"); await warte(1500); await bild("abriss wartet");
    ist("noch nicht gespeichert, Hinweis in der Seite", [da("riss2"), !!await leiste()], [[], true]);
    await starte(7200, 2); await warte(8000); await bild("abriss cardfold");
    ist("nach dem Neustart von selbst genau einmal gespeichert", da("riss2"), ["riss-2"]);
  },
  /// Nur Windows: Das Setup läuft bei offenem, verbundenem Browser über Cardfold, das nur noch als Symbol neben der Uhr da ist, danach geht es ohne neues Verbinden weiter.
  async aktualisieren() {
    await starte(7200, 2);
    await gehe("anmeldung", 2500); await waehle(0); await warte(1000); const vorher = await werte();
    ist("vor der Aktualisierung verbunden", vorher.split("|").every(Boolean), true);
    schirm("klein"); await warte(3000);
    ist("Cardfold ist nur noch neben der Uhr", [schirm("bild").length, cardfold.exitCode], [0, null]);
    await gehe("anmeldung", 2500); await waehle(0); await warte(1500); ist("dort weiter verbunden", await werte(), vorher);
    const weg = new Promise(r => cardfold.once("exit", r)), ab = Date.now();
    execFileSync(process.env.CARDFOLD_SETUP, ["/VERYSILENT", "/SUPPRESSMSGBOXES", "/CURRENTUSER", "/LANG=de", `/LOG=${join(A, "aktualisieren.log")}`], { timeout: 180000 });
    console.log(`       Setup bei offenem Browser: ${Math.round((Date.now() - ab) / 1000)} s`);
    ist("das alte Cardfold hat sich dafür beendet", await Promise.race([weg.then(() => true), warte(3000).then(() => false)]), true);
    console.log(`       Programmordner danach: ${readdirSync(dirname(process.env.CARDFOLD_EXE)).join(", ")}`);
    await starte(7200, 2); await gehe("anmeldung", 3000); await waehle(0, undefined, "nach der Aktualisierung"); await warte(1500);
    ist("nach der Aktualisierung: Anmeldung ohne neues Verbinden", await werte(), vorher);
  },
};
let schlecht = 1;
if (WINDOWS) execFileSync("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", fileURLToPath(new URL("bildschirm.ps1", import.meta.url)), HILFE], { stdio: "inherit" });
// Programme anhalten (SIGSTOP) kann nur Linux, das Setup gibt es nur unter Windows.
try { await starte(7200, 2); schlecht = await spiele(F, Object.keys(F).filter(k => k !== (WINDOWS ? "abriss" : "aktualisieren"))); } catch (e) { console.log(`FEHLER ${e.stack}`); }
// Wartet Cardfold auf den Test (Rückfrage, Entsperren), zählt nur die Zeit nach dessen Eingabe als Arbeitszeit.
for (const d of dauern) { const t = eingaben.findLast(t => t > d.ab && t <= d.ab + d.ms + 50); d.arbeit = t ? Math.max(0, d.ab + d.ms - t) : d.ms; d.gewartet = !!t; }
console.log("längste Anfragen: " + dauern.toSorted((a, b) => b.ms - a.ms).slice(0, 12).map(d => `${d.aktion} ${d.ms}${d.gewartet ? ` (nach der Eingabe ${d.arbeit})` : ` (endet ${((d.ab + d.ms) % 30000 / 1000).toFixed(1)} s nach dem Codewechsel)`}`).join(", "));
console.log("längste Arbeitszeit: " + dauern.toSorted((a, b) => b.arbeit - a.arbeit).slice(0, 12).map(d => `${d.aktion} ${d.arbeit}`).join(", "));
await beende();
ende(schlecht ? 1 : 0);
