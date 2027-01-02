// Prüft die gebaute Firefox-Erweiterung in einem unsichtbaren, getrennten Firefox mit nachgestelltem Cardfold:
//   node browser/pruefung/lauf.mjs <firefox.exe> <Arbeitsordner> [Fall,Fall…] [Ordner mit entpacktem KeePassXC-Browser]
// Der Arbeitsordner nimmt Profil, Testfassung und Bildschirmfotos auf. Ohne Registry, ohne echtes Cardfold: In der
// Testfassung ersetzt ein Port zu diesem Programm das Native Messaging.
import { cpSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { Gegenstelle, ERZEUGT } from "./gegenstelle.mjs";
import { PORT, SEITE, ANBIETER } from "./seiten.mjs";
import { buehne, warte } from "./buehne.mjs";

const [firefox, arbeit, nurFaelle, kpxc] = process.argv.slice(2);
if (!firefox || !arbeit) { console.log("Aufruf: node lauf.mjs <firefox.exe> <Arbeitsordner> [Fälle]"); process.exit(2); }

const g = new Gegenstelle([
  { uuid: "a1", name: "Beispielkonto", adressen: ["127.0.0.1"], werte: { user: "erika", password: "geheim-1", otp: "246810" }, kph: [{ name: "Filiale", wert: "0815" }] },
  { uuid: "b1", name: "Bankkarte mit Anmeldung", adressen: ["bank.localhost"], werte: { user: "erika", password: "bank-1", number: "5555555555554444", exp: "01/30", cvv: "321" } },
  { uuid: "k1", name: "Testkarte", werte: { number: "4111111111111111", exp: "08/29", cvv: "123", holder: "ERIKA MUSTER" } },
  { uuid: "m1", name: "Bonusclub", werte: { member: "M1234" } },
  { uuid: "h1", name: "Router", adressen: ["fritz.box"], werte: { user: "admin", password: "router-1" } },
  { uuid: "o1", name: "Forum", adressen: ["forum.example"], werte: { user: "erika", password: "forum-1" } },
  { uuid: "p1", name: "Anbieterkonto", adressen: ["konto.beispiel.localhost"], werte: { user: "erika@example.com", password: "anbieter-1", otp: "135790" } },
  { uuid: "v1", name: "Vorab angelegt", werte: { user: "vorab@example.com", password: "vorab-1" } },
  { uuid: "f1", name: "Fremdes Konto", adressen: ["anders.example"], werte: { user: "x", password: "nie-hier", otp: "999999" } },
]);

// ---- Port der Erweiterung: Ereignisstrom hin, POST zurück ----
let strom = null;
const melde = m => strom?.write(`data: ${JSON.stringify(m)}\n\n`);
function anfrage(q, r) {
  if (q.url === "/port") { r.setHeader("content-type", "text/event-stream"); r.write("\n"); strom = r; return true; }
  if (q.url !== "/senden") return false;
  let b = ""; q.on("data", d => { b += d; });
  q.on("end", () => { r.end(); const m = JSON.parse(b); if (g.laeuft) { const a = g.empfangen(m); if (a && g.verschluckt !== m.action) melde(a); } else if (g.getrennt) melde({ action: m.action, errorCode: "1", error: "Cardfold läuft nicht" }); });
  return true;
}
function hintergrund(q) {
  const echt = 'api.runtime.connectNative("de.physikalis.cardfold")';
  if (!q.includes(echt)) throw new Error("Aufruf des Native Messaging nicht gefunden");
  return q.replace(echt, "testPort()").replace("api.commands.onCommand.addListener(", "globalThis.testKuerzel = (") + `
function testPort() {
  const h = [], e = [], s = new EventSource("${SEITE}/port"), vor = [];
  let auf = false;
  const los = m => fetch("${SEITE}/senden", { method: "POST", body: JSON.stringify(m) });
  s.onopen = () => { auf = true; vor.splice(0).forEach(los); };
  s.onmessage = async m => {
    const d = JSON.parse(m.data), tab = (await browser.tabs.query({ active: true }))[0];
    if (d.test === "kuerzel") testKuerzel("ausfuellen", tab);
    else if (d.test === "fenster") browser.tabs.create({ url: "fenster.html?tab=" + tab.id, active: false });
    else h.forEach(f => f(d));
  };
  s.onerror = () => { s.close(); e.forEach(f => f()); };
  return { onMessage: { addListener: f => h.push(f) }, onDisconnect: { addListener: f => e.push(f) }, postMessage: m => auf ? los(m) : vor.push(m) };
}
`;
}
const { bereit, bestaetige, c, ruf, js, gehe, geheZu, kinder, klick, taste, tasteIn, tippeIn, werte, teile, symbole, menue, leiste, bild, waehle, imFenster, imSuchfenster, aufFenster, ist, spiele, ende, installiere } =
  await buehne({ art: "firefox", programme: [firefox], arbeit, anfrage, hintergrund });

/// KeePassXC-Browser bekommt einen Namen, den es nicht gibt: auch hier nie das echte Cardfold.
function kpxcKopie() {
  const o = join(resolve(arbeit), "kpxc");
  cpSync(kpxc, o, { recursive: true });
  const f = join(o, "background/client.js"), q = readFileSync(f, "utf8"), w = "connectNative(keepassClient.nativeHostName)";
  if (!q.includes(w)) throw new Error("connectNative in KeePassXC-Browser nicht gefunden");
  writeFileSync(f, q.replace(w, 'connectNative("cardfold.pruefung.gibt.es.nicht")'));
  return o;
}

/// Ausmessen der Kästen der Erweiterung (nur mit SPRACHE, siehe sprachen.mjs)
const messen = () => js(`(() => {
  const fehler = [], h = [...document.documentElement.children].filter(e => e.popover === "manual" && e.shadowRoot && e.getBoundingClientRect().width > 40);
  for (const e of h) for (const k of e.shadowRoot.querySelectorAll("*")) {
    if (k.closest("svg")) continue;
    const r = k.getBoundingClientRect(), t = k.textContent.trim().slice(0, 30);
    if (!r.width) continue;
    if (r.left < 0 || r.right > innerWidth + .5 || r.top < 0 || r.bottom > innerHeight + .5) fehler.push("außerhalb: " + t);
    if (k.scrollWidth > k.clientWidth + 1 && k.clientWidth) fehler.push("abgeschnitten: " + t);
    if (k.localName === "button") for (const [x, y] of [[r.left + 9, r.top + 9], [r.right - 9, r.bottom - 9], [(r.left + r.right) / 2, (r.top + r.bottom) / 2]])
      if (e.shadowRoot.elementFromPoint(x, y)?.closest("button") !== k) fehler.push("verdeckt: " + t);
  }
  return h.length + " Kasten" + (fehler.length ? ": " + [...new Set(fehler)].join("; ") : "");
})()`);

const F = {
  async verbinden() {
    await gehe("anmeldung"); await bereit();
    ist("vor dem Verbinden: Symbole da", (await symbole()).length, 2);
    await waehle(1);
    for (let i = 0; i < 50 && !g.verknuepft.size; i++) await warte(200);
    ist("Verbinden aus dem Menü im Feld", [...g.verknuepft.keys()], ["Test"]);
  },
  async anmeldung() {
    await gehe("anmeldung");
    ist("nichts ohne Klick eingesetzt", await werte(), "|");
    ist("keine Werte vor dem Klick angefordert", g.protokoll.some(p => p.action === "cardfold-werte"), false);
    await waehle(0, c, "anmeldung");
    ist("Benutzer und Passwort", await werte(), "erika|geheim-1");
    ist("nur die nötigen Werte angefordert", g.protokoll.filter(p => p.action === "cardfold-werte").at(-1).rollen.includes("otp"), false);
  },
  async netcup() { await gehe("netcup"); ist("Symbol im TAN-Feld", (await symbole()).length, 1); await waehle(0, c, "netcup"); ist("Code auf reiner Codeseite", await werte(), "246810"); },
  async kaestchen() { await gehe("kaestchen"); await waehle(0, c, "kaestchen"); ist("Code in Kästchen", await werte(), "2|4|6|8|1|0"); },
  async karte() {
    await gehe("karte"); const vorher = g.protokoll.length; await waehle(0, c, "karte", 1);
    ist("Karte", await werte(), "4111111111111111|08/29|123|ERIKA MUSTER");
    await gehe("auswahl"); await waehle(0, c, "", 1); ist("Ablauf in Auswahllisten", await werte(), "4111111111111111|8|2029");
    await gehe("gruppen"); await waehle(0, c, "gruppen", 1); ist("Nummer in vier Gruppen, MM und JJ getrennt", await werte(), "4111|1111|1111|1111|08|29|123");
    ist("Prüfnummer nur, wenn das Feld da ist", g.protokoll.slice(vorher).filter(p => p.action === "cardfold-werte").map(p => p.rollen.includes("cvv")), [true, false, true]);
  },
  async bank() {
    const bank = async k => { await ruf("browsingContext.navigate", { context: c, url: `http://bank.localhost:${PORT}/${k}`, wait: "complete" }); await warte(1200); await waehle(0); return werte(); };
    ist("Eintrag mit Karte und Anmeldung: Karte auf der Seite der Bank", await bank("karte"), "5555555555554444|01/30|321|");
    ist("und dort seine Anmeldung", await bank("anmeldung"), "erika|bank-1");
  },
  async mitglied() { await gehe("mitglied"); await waehle(0, c, "mitglied", 1); ist("Mitgliedsnummer", await werte(), "|M1234"); },
  async kph() { await gehe("kph"); await waehle(0); ist("Zusatzfeld „KPH: Filiale“", await werte(), "erika|0815|geheim-1"); },
  async spaet() { await gehe("spaet", 2600); await waehle(0); ist("nachgeladenes Feld", await werte(), "246810"); },
  async dialog() { await gehe("dialog"); await waehle(0, c, "dialog"); ist("modaler Dialog", await werte(), "erika|geheim-1"); },
  async schatten() { await gehe("schatten"); await waehle(0); ist("Feld im Schattenbaum", await werte(), "erika|geheim-1"); },
  async zwei() { await gehe("zwei"); const s = await symbole(); await waehle(s.length - 1); ist("nur das gewählte Formular", await werte(), "|erika|geheim-1"); },
  async rahmen() {
    await gehe("rahmen", 1800);
    const kind = (await kinder())[0];
    await waehle(0, kind); ist("Rahmen derselben Adresse", await werte(kind), "erika|geheim-1");
  },
  async fremdrahmen() {
    await gehe("fremdrahmen", 1800);
    const kind = (await kinder())[0];
    await waehle(0, kind); await imSuchfenster(async () => {}); ist("fremder Rahmen bekommt die Anmeldung der Seite nicht", await werte(kind), "|");
    g.fragen.length = 0; await waehle(0, kind);
    await imSuchfenster(async () => { await imFenster("setze", "#suche", "beispielkonto"); await warte(700); await imFenster("klick", "#treffer .eintrag"); await warte(1500); });
    ist("bewusst gewählt: eine Rückfrage mit der Adresse des Rahmens, dann eingesetzt", [await werte(kind), g.fragen], ["erika|geheim-1", [`fremd http://localhost:${PORT}`]]);
    await gehe("netcup"); // Fokus zurück in die Hauptseite
  },
  async bezahlen() {
    await gehe("bezahlen", 2000);
    const k = await kinder();
    const s = (await symbole(k[0]))[0]; await klick(s.x + 10, s.y + 10, k[0]); await warte(700); await bild("bezahlen");
    const m = await menue(); await klick(m.x + 60, m.y + 105); await warte(1600);
    ist("Karte über drei Rahmen eines Zahlungsdienstes, eine Auswahl", [await werte(k[0]), await werte(k[1]), await werte(k[2])], ["4111111111111111", "08/29", "123"]);
  },
  async bezahlenflach() {
    await gehe("bezahlenflach", 2000);
    const k = await kinder(); ist("flache Rahmen: Symbol in jedem", (await Promise.all(k.map(symbole))).map(l => l.length), [1, 1, 1]);
    const s = (await symbole(k[0]))[0]; await klick(s.x + 10, s.y + 10, k[0]); await warte(700); await bild("bezahlenflach");
    const m = await menue(); await klick(m.x + 60, m.y + 105); await warte(1600);
    ist("flache Rahmen: Karte nach einer Auswahl", await Promise.all(k.map(werte)), ["4111111111111111", "08/29", "123"]);
  },
  async unterdomaene() {
    await geheZu(`${ANBIETER}/ruck`, 2000); let k = (await kinder())[0];
    await waehle(0, k); ist("Rahmen auf anderer Unterdomäne: Anmeldung der Seite", await werte(k), "erika@example.com|anbieter-1");
    await geheZu(`${ANBIETER}/rcode`, 2000); k = (await kinder())[0];
    await waehle(0, k); ist("und der Code im nächsten Schritt", await werte(k), "135790");
  },
  async abgeschottet() {
    await gehe("abgeschottet", 1800);
    ist("Rahmen ohne eigenen Ursprung: kein Symbol", (await symbole((await kinder())[0])).length, 0);
  },
  async erstellen() {
    g.fragen.length = 0;
    await geheZu(`${ANBIETER}/konto`, 2000); let k = (await kinder())[0];
    ist("Kontoerstellung: Symbole bei Adresse und beiden Passwörtern", (await symbole(k)).length, 3);
    // Zeilen: Anbieterkonto, Passwort erzeugen, Anderen Eintrag suchen
    await waehle(1, k, "erstellen", 1);
    ist("erzeugtes Passwort in beiden Feldern", await werte(k), `|||${ERZEUGT}|${ERZEUGT}||`);
    await tippeIn("[name=appleId]", "neu@example.com", k);
    const b = JSON.parse(await js(`JSON.stringify(document.querySelector("button").getBoundingClientRect())`, k)); await klick(b.x + 5, b.y + 5, k); await warte(2500);
    const l = await leiste(), vor = g.gesendet.length; await bild("erstellen");
    if (l) { await bestaetige(); await warte(700); }
    const d = g.gesendet.at(-1);
    ist("gespeichert mit der Adresse der Seite, nicht des Rahmens", [g.gesendet.length - vor, d?.login, d?.password, d?.url], [1, "neu@example.com", ERZEUGT, ANBIETER]);
    // Vorab angelegter Eintrag ohne Adresse, über die Suche
    await geheZu(`${ANBIETER}/konto`, 2000); k = (await kinder())[0];
    await waehle(1, k, "", 2);
    const r = await imSuchfenster(async () => {
      await imFenster("setze", "#suche", "vorab"); await warte(700); await imFenster("klick", "#treffer .eintrag"); await warte(1500);
      const w = await werte(k); await imFenster("klick", "#tun"); await warte(1200); return w;
    });
    ist("Eintrag ohne Adresse nach Rückfrage eingesetzt, beide Passwörter", [r, g.fragen], ["||vorab@example.com|vorab-1|vorab-1||", [`fremd http://anmeldung.beispiel.localhost:${PORT}`]]);
    ist("Adresse der Seite ergänzt", g.eintraege.find(e => e.uuid === "v1").adressen, ["konto.beispiel.localhost"]);
  },
  async abgelehnt() {
    g.zustimmen = false; await gehe("anmeldung"); await waehle(0, c, "", 1);
    const r = await imSuchfenster(async () => { await imFenster("setze", "#suche", "fremdes"); await warte(700); await imFenster("klick", "#treffer .eintrag"); await warte(1300); return imFenster("text"); });
    ist("Rückfrage abgelehnt: nichts eingesetzt", [await werte(), /Nicht ausgeführt/.test(r)], ["|", true]);
    g.zustimmen = true;
  },
  async heimnetz() {
    g.fragen.length = 0; const R = `http://fritz.box:${PORT}`, O = `http://forum.example:${PORT}`;
    await geheZu(`${R}/anmeldung`); ist("http: nichts von selbst", [await werte(), g.fragen], ["|", []]);
    g.zustimmen = false; await waehle(0, c, "heimnetz", 1); ist("http ohne Zustimmung: nichts", [await werte(), g.fragen.length], ["|", 1]); g.zustimmen = true;
    await geheZu(`${R}/anmeldung`); await waehle(0, c, "", 1); ist("Gerät im eigenen Netz nach Warnung", await werte(), "admin|router-1");
    await geheZu(`${R}/anmeldung`); await waehle(0, c, "", 1); ist("danach ohne weitere Frage", [await werte(), g.fragen.length], ["admin|router-1", 2]);
    for (const n of [3, 4]) { await geheZu(`${O}/anmeldung`); await waehle(0, c, "", 1); ist("öffentliche http-Seite: jedes Mal fragen", [await werte(), g.fragen.length], ["erika|forum-1", n]); }
    await geheZu(`${O}/karte`); ist("Karten nie auf http", (await symbole()).length, 0);
  },
  async harmlos() { await gehe("harmlos"); ist("keine Symbole bei Postleitzahl, Gutschein, Suche", (await symbole()).length, 0); },
  async csp() { await gehe("csp"); await waehle(0); ist("Seite mit strenger Inhaltsrichtlinie", await werte(), "erika|geheim-1"); },
  async nachgemacht() {
    await gehe("anmeldung");
    const s = (await symbole())[0];
    await js(`(()=>{const h=[...document.querySelectorAll("[popover]")];for(const e of h)for(const n of ["mousedown","click"])e.dispatchEvent(new MouseEvent(n,{bubbles:true,composed:true,clientX:${s.x + 10},clientY:${s.y + 10}}));h.forEach(e=>e.click())})()`);
    await warte(500);
    ist("nachgemachter Klick öffnet nichts", await menue() ?? null, null);
    await gehe("durchsichtig"); await waehle(0);
    ist("durchsichtig gemachtes Menü setzt nichts ein", await werte(), "|");
    await gehe("ueberdeckt"); await waehle(0, c, "ueberdeckt");
    ist("ständig überdecktes Menü setzt nichts ein", await werte(), "|");
  },
  async tastatur() {
    await gehe("anmeldung"); await js(`document.querySelector("[name=password]").focus()`);
    const s = (await symbole())[1]; await klick(s.x + 10, s.y + 10); await warte(450); await taste("\uE015", "\uE013", "\uE007"); await warte(700);
    ist("Auswahl mit Pfeil und Enter, Formular nicht abgeschickt", [await werte(), await js("location.pathname")], ["erika|geheim-1", "/anmeldung"]);
  },
  async lauscher() { await gehe("lauscher"); await waehle(0); ist("Seite sieht nur die Eingabe im Zielfeld", await js(`[...new Set(gesehen)].filter(x=>!/^click:div$/.test(x)).join()`), "input:username,input:password"); },
  async speichern() {
    const tippe = async (k, v) => { await js(`document.querySelector("[name=${k}]").focus()`); await taste(...v); };
    await gehe("anmeldung"); await tippe("username", "max"); await tippe("password", "neu-1"); await taste("\uE007"); await warte(2500);
    ist("nach dem Anmelden auf der nächsten Seite", await js("location.pathname"), "/danach");
    const l = await leiste(); await bild("speichern");
    ist("Speicherfrage", !!l, true);
    if (l) { const vor = g.gesendet.length; await bestaetige(); await warte(600); const d = g.gesendet.at(-1); ist("gespeichert wie von KeePassXC-Browser (ohne „key“)", [g.gesendet.length - vor, d?.login, d?.password, d?.url, d && "key" in d], [1, "max", "neu-1", SEITE, false]); }
    await gehe("zeigen"); await tippe("username", "max"); await tippe("password", "halb"); await klick(500, 40); await warte(2500);
    ist("„Passwort anzeigen“ gilt nicht als Anmeldung", [await js("p.type"), await leiste() ?? null], ["text", null]);
    await gehe("danach"); await gehe("anmeldung"); await waehle(0); await klick(300, 300); await js(`document.querySelector("button").focus()`); await taste("\uE007"); await warte(2500);
    ist("bekannte Anmeldung: keine Frage", await leiste() ?? null, null);
  },
  async kaesten() {
    for (const breite of [1280, 480, 320]) {
      await ruf("browsingContext.setViewport", { context: c, viewport: { width: breite, height: 700 } });
      await gehe("anmeldung", 1800);
      const s = (await symbole())[0]; await klick(s.x + 10, s.y + 10); await warte(600); await bild(`${process.env.SPRACHE} ${breite} menue`);
      ist(`${breite}: Menü`, await messen(), "1 Kasten");
      await gehe("anmeldung", 1500); await js(`document.querySelector("[name=username]").focus()`); await taste(..."ein.langer.benutzername.ohne.leerzeichen@example.com");
      await js(`document.querySelector("[name=password]").focus()`); await taste(..."neu-1"); await taste("\uE007"); await warte(2500);
      await bild(`${process.env.SPRACHE} ${breite} speichern`);
      ist(`${breite}: Speicherfrage`, await messen(), "1 Kasten");
    }
    await ruf("browsingContext.setViewport", { context: c, viewport: null });
  },
  async zweistufig() {
    const tippe = async (k, v) => { await js(`document.querySelector("[name=${k}]").focus()`); await taste(...v); };
    await gehe("kennung"); await tippe("username", "moritz"); await taste("\uE007"); await warte(1500);
    await tippe("password", "zwei-1"); await taste("\uE007"); await warte(2500);
    const l = await leiste(), vor = g.gesendet.length;
    if (l) { await bestaetige(); await warte(600); }
    ist("Anmeldung in zwei Schritten: Benutzername gemerkt", [g.gesendet.length - vor, g.gesendet.at(-1)?.login, g.gesendet.at(-1)?.password], [1, "moritz", "zwei-1"]);
    await gehe("kennung"); await waehle(0); ist("erste Stufe ausgefüllt", await werte(), "erika");
    await gehe("passwort"); await waehle(0); ist("zweite Stufe ausgefüllt", await werte(), "geheim-1");
  },
  async aendern() {
    const tippe = async (k, v) => { await js(`document.querySelector("[name=${k}]").focus()`); await taste(...v); };
    await gehe("aendern"); await waehle(0); ist("neues Passwort bleibt leer", await werte(), "erika|geheim-1||");
    await tippe("neu", "neu-2"); await tippe("neu2", "neu-2"); await taste("\uE007"); await warte(2500);
    const l = await leiste(); await bild("aendern");
    if (l) { await bestaetige(); await warte(600); }
    ist("geändertes Passwort zum vorhandenen Eintrag", [g.gesendet.at(-1)?.uuid, g.gesendet.at(-1)?.password], ["a1", "neu-2"]);
  },
  /// Die Verbindung zu Cardfold reißt während einer Anfrage ab: nichts hängt, nichts Getipptes geht verloren, nichts doppelt.
  async abriss() {
    const tippe = async (k, v) => { await js(`document.querySelector("[name=${k}]").focus()`); await taste(...v); };
    const melde_an = async (user, pass) => { await gehe("anmeldung"); await tippe("username", user); await tippe("password", pass); await taste("\uE007"); await warte(2500); };
    // Ohne Cardfold antwortet der Vermittler auf alles mit „gesperrt“.
    const reisse = () => { g.getrennt = true; melde({ action: "database-locked", getrennt: true }); }, verbinde = () => { g.laeuft = true; g.getrennt = false; melde({ action: "database-unlocked" }); }, mal = user => g.gesendet.filter(d => d.login === user).length;
    await gehe("anmeldung"); g.laeuft = false; await waehle(0); reisse(); await warte(600); await bild("abriss ausfuellen");
    ist("Abriss beim Ausfüllen: Meldung statt Warten", [await werte(), !!await leiste()], ["|", true]);
    verbinde(); await warte(900); await waehle(0); ist("danach wieder ausgefüllt", await werte(), "erika|geheim-1");

    await melde_an("riss", "riss-1"); g.laeuft = false; await bestaetige(); await warte(500); reisse(); await warte(900); await bild("abriss wartet");
    ist("Abriss vor dem Speichern: Hinweis, nichts gespeichert", [!!await leiste(), mal("riss")], [true, 0]);
    verbinde(); await warte(7000); ist("nach dem Verbinden von selbst genau einmal gespeichert", mal("riss"), 1);

    await melde_an("doppelt", "doppelt-1"); g.verschluckt = "set-login"; await bestaetige(); await warte(500);
    g.eintraege.push({ uuid: "d1", name: "Schon da", adressen: ["127.0.0.1"], werte: { user: "doppelt", password: "doppelt-1" } });
    g.verschluckt = null; reisse(); verbinde(); await warte(3000);
    ist("schon gespeichert, nur die Antwort fehlt: nicht doppelt", mal("doppelt"), 1); g.eintraege.pop();

    await melde_an("zu", "zu-1"); g.offen = false; await bestaetige(); await warte(2000); await bild("nicht gespeichert");
    ist("beim Speichern gesperrt: Frage bleibt", [!!await leiste(), mal("zu")], [true, 0]);
    await gehe("danach", 2000); ist("auch auf der nächsten Seite", !!await leiste(), true);
    const vor = g.protokoll.length; await bestaetige(); await warte(1200);
    ist("erneut speichern bittet um Entsperren", g.protokoll.slice(vor).some(p => p.entsperren), true);
    g.offen = true; verbinde(); await warte(2500); ist("danach gespeichert", [mal("zu"), g.gesendet.at(-1).password], [1, "zu-1"]);
  },
  async gesperrt() {
    await gehe("anmeldung"); g.offen = false; melde({ action: "database-locked" }); await warte(900);
    const vor = g.protokoll.length; await waehle(0, c, "gesperrt");
    ist("gesperrt: Klick bittet um Entsperren, setzt nichts ein", [g.protokoll.slice(vor).some(p => p.entsperren), await werte()], [true, "|"]);
    g.offen = true; melde({ action: "database-unlocked" }); await warte(900); await waehle(0);
    ist("nach dem Entsperren ohne Neuladen", await werte(), "erika|geheim-1");
  },
  async kuerzel() {
    await gehe("netcup"); melde({ test: "kuerzel" }); await warte(900);
    ist("Tastenkürzel: einzige passende Anmeldung sofort", await werte(), "246810");
    g.eintraege.at(-1).adressen.push("127.0.0.1");
    await gehe("anmeldung"); melde({ test: "kuerzel" }); await warte(900);
    ist("Tastenkürzel: bei mehreren Menü statt Raten", [await werte(), !!await menue()], ["|", true]);
    g.eintraege.at(-1).adressen.pop();
  },
  async zweiErweiterungen() {
    g.kpxc = true; melde({ action: "database-unlocked" }); await gehe("anmeldung", 1500); await bild("zwei");
    ist("Hinweis auf zwei Erweiterungen", !!(await leiste()), true);
    await gehe("anmeldung", 1500); ist("nur einmal", await leiste() ?? null, null);
    const tippe = async (k, v) => { await js(`document.querySelector("[name=${k}]").focus()`); await taste(...v); };
    await tippe("username", "doppelt"); await tippe("password", "doppelt-1"); await taste("\uE007"); await warte(2500);
    ist("Speicherfrage nur von KeePassXC-Browser", await leiste() ?? null, null);
    if (kpxc) {
      await installiere(kpxcKopie()); await warte(2500);
      await gehe("anmeldung", 4500); await bild("zwei kpxc");
      const s = await symbole(), f = JSON.parse(await js(`JSON.stringify((r=>({x:r.x,w:r.width}))(document.querySelector("[name=username]").getBoundingClientRect()))`));
      // Das fremde Symbol liegt in einem geschlossenen Schattenbaum; an seiner Stelle meldet die Seite nicht mehr das Feld.
      const fremd = await js(`(x=>{const e=document.elementFromPoint(x,${s[0]?.y + 10});return !!e&&e.localName!=="input"})(${f.x + f.w - 16})`);
      ist("Symbole beider Erweiterungen nebeneinander im Feld", [fremd, s.length, s[0].x > f.x + f.w / 2 && s[0].x + 20 < f.x + f.w - 26], [true, 2, true]);
      await waehle(1); ist("eine Auswahl füllt einmal", await werte(), "erika|geheim-1");
    }
    g.kpxc = false; melde({ action: "database-unlocked" });
  },
  async fenster() {
    await gehe("netcup");
    const da = aufFenster();
    melde({ test: "fenster" }); await da; await warte(900);
    const text = await imFenster("text");
    ist("Menü des Symbolleistenknopfs: nur Passendes", [/Beispielkonto/.test(text), /Fremdes Konto/.test(text), /Testkarte/.test(text)], [true, false, false]);
    await imFenster("klick", "#liste .eintrag"); await warte(1200);
    ist("Code aus dem Menü eingesetzt", await werte(), "246810");
    await imFenster("setze", "#suche", "fremd"); await warte(500);
    await imFenster("klick", "#treffer .eintrag"); await warte(1500);
    ist("Eintrag mit anderer Adresse nach Rückfrage", await werte(), "999999");
    await imFenster("klick", "#tun"); await warte(1500);
    ist("Adresse einem anderen Eintrag hinzugefügt", [g.eintraege.at(-1).adressen, /Fremdes Konto/.test(await imFenster("text"))], [["anders.example", "127.0.0.1"], true]);
    g.eintraege.at(-1).adressen.pop();
    ist("nichts Geheimes gespeichert", (await imFenster("speicher")).match(/geheim|246810|4111|neu-|erika|max|vorab|router/), null);
    await imFenster("klick", "#sperren"); await warte(900);
    ist("sperren aus dem Menü", [g.offen, /entsperren/.test(await imFenster("text"))], [false, true]);
    g.offen = true;
  },
};
ende(await spiele(F, nurFaelle ? ["verbinden", ...nurFaelle.split(",")] : Object.keys(F).filter(k => k !== "kaesten")) ? 1 : 0);
