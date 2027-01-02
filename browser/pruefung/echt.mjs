// Spielt die Erweiterung mit dem echten Cardfold durch: echtes Native Messaging, echte Rückfragefenster. Nur für
// GitHub (.github/workflows/pc.yml, Auftrag „erweiterung“): Cardfold läuft dort unter Xvfb mit einem Testtresor.
//   node browser/pruefung/echt.mjs firefox|chromium <Arbeitsordner> <Testtresor.kdbx> <Browser> [chromedriver]
import { execFileSync } from "node:child_process";
import { createHmac } from "node:crypto";
import { join, resolve } from "node:path";
import { PORT, ANBIETER } from "./seiten.mjs";
import { buehne, warte } from "./buehne.mjs";

if (process.platform !== "linux" || !process.env.GITHUB_ACTIONS) { console.log("Nur auf GitHub: Auf einem Rechner mit eigenem Cardfold ginge der Lauf an dessen Tresor."); process.exit(2); }
const [art, arbeit, tresor, ...programme] = process.argv.slice(2);
const A = resolve(arbeit);

// ---- Cardfold-Fenster ----
const BREIT = 1280, HOCH = 860, PRIMAER = [0x00, 0x69, 0x6e];
const punkte = () => execFileSync("import", ["-window", "root", "-depth", "8", "rgb:-"], { maxBuffer: 1 << 26 });
const hell = (p, x, y) => { const i = (y * BREIT + x) * 3; return p[i] + p[i + 1] + p[i + 2]; };
const RAND = [[3, 400], [640, 3], [BREIT - 4, 400], [640, HOCH - 4], [3, 3], [BREIT - 4, HOCH - 4]];
execFileSync("xdotool", ["mousemove", "6", String(HOCH - 6), "sleep", "0.5"]);
const ruhig = punkte();
if (RAND.filter(([x, y]) => hell(ruhig, x, y) > 300).length < 4) { console.log("Cardfold-Fenster nicht zu sehen"); process.exit(2); }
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
let bilder = 0;
/// Wartet auf die Rückfrage, fotografiert sie und bestätigt (oder bricht mit einem Klick daneben ab) → kam sie?
async function rueckfrage(name, ja = true) {
  let k = null;
  for (let i = 0; i < 25 && !k; i++) { await warte(300); k = knopf(); }
  execFileSync("import", ["-window", "root", join(A, `cardfold ${++bilder} ${name}.png`)]);
  if (!k) return false;
  const [x, y] = ja ? k : [6, HOCH - 6];
  execFileSync("xdotool", ["mousemove", x, y, "sleep", "0.3", "click", "1", "sleep", "0.3", "mousemove", 6, HOCH - 6]); // unter dem Zeiger hätte der nächste Knopf eine andere Farbe
  await warte(1200);
  return true;
}
/// Kommt innerhalb von zwei Sekunden keine Rückfrage?
const keineFrage = async () => { await warte(2000); return knopf() === null; };

/// Stand des Tresors auf der Platte, gelesen von KeePassXC
function gespeichert() {
  const xml = execFileSync("keepassxc-cli", ["export", "-q", "-f", "xml", tresor], { input: "nur-zum-testen-1\n", encoding: "utf8" }).replace(/<History>.*?<\/History>/gs, "");
  const klar = t => t.replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&quot;/g, '"').replace(/&apos;/g, "'").replace(/&amp;/g, "&");
  return [...xml.matchAll(/<Entry>.*?<\/Entry>/gs)].map(([e]) => Object.fromEntries([...e.matchAll(/<Key>(.*?)<\/Key>\s*<Value[^>]*?(?:\/>|>(.*?)<\/Value>)/gs)].map(m => [m[1], klar(m[2] ?? "")])));
}
/// Zwei-Faktor-Code des Beispielkontos, mit Nachbarn für den Wechsel während des Laufs
const codes = () => [-1, 0, 1].map(d => {
  const z = Buffer.alloc(8); z.writeUInt32BE(Math.floor(Date.now() / 30000) + d, 4);
  const h = createHmac("sha1", Buffer.from("Hello!\xde\xad\xbe\xef", "latin1")).update(z).digest(), o = h[19] & 15;
  return String((h.readUInt32BE(o) & 0x7fffffff) % 1e6).padStart(6, "0");
});

const { gehe, geheZu, kinder, klick, taste, tippeIn, js, werte, symbole, menue, leiste, bild, waehle, imFenster, imSuchfenster, ist, spiele, ende } =
  await buehne({ art, programme, arbeit, frist: 600000 });
const KARTE = "4111111111111111";
const speichern = async () => { const l = await leiste(); if (l) await klick(l.x + 60, l.y + l.h - 30); return !!l; };
let erzeugt = "";

const F = {
  async verbinden() {
    await gehe("anmeldung", 2500);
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
    await gehe("bezahlen", 3000);
    const k = await kinder(), s = (await symbole(k[0]))[0];
    await klick(s.x + 10, s.y + 10, k[0]); await warte(900); await bild("bezahlen");
    const m = await menue(); await klick(m.x + 60, m.y + 50); await warte(2000);
    ist("Kreditkarte in drei fremden Rahmen (Zahlungsdienst), eine Auswahl", await Promise.all(k.map(werte)), [KARTE, "08/29", "123"]);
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
    await waehle(1, k, "neues konto", 1); await warte(1000);
    const w = (await werte(k)).split("|"); erzeugt = w[3];
    ist("erzeugtes Passwort in beiden Feldern", [erzeugt.length >= 12, w[3] === w[4]], [true, true]);
    await tippeIn("[name=appleId]", "neu@example.com", k); await tippeIn("button", "", k); await warte(3000); await bild("speichern");
    ist("Speicherfrage", await speichern(), true); await warte(2500);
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
    ist("Frage in der Seite", await speichern(), true); ist("Rückfrage in Cardfold", await rueckfrage("aktualisieren"), true); await warte(1500);
    ist("neues Passwort im Tresor", gespeichert().filter(e => e.Title === "Beispielkonto").map(e => e.Password), ["neu-2"]);
    await gehe("anmeldung", 2000); await waehle(0); await warte(800); ist("und auf der Seite", await werte(), "erika|neu-2");
  },
};
ende(await spiele(F, Object.keys(F)) ? 1 : 0);
