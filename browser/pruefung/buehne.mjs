// Unsichtbarer Browser mit eigenem Profil, geladener Erweiterung und Testserver, gesteuert über WebDriver BiDi.
// Firefox spricht BiDi selbst, Chromium über chromedriver.
import { spawn } from "node:child_process";
import http from "node:http";
import { cpSync, rmSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { PORT, SEITE, seite } from "./seiten.mjs";

const BIDI = 18198;
export const warte = ms => new Promise(r => setTimeout(r, ms));
const NAMEN = ["fritz.box", "forum.example"]; // zeigen auf den Testserver

/// `art` = firefox oder chromium, `programme` = [Browser, chromedriver], `arbeit` = Ordner für Profil, Testfassung und Bilder.
/// `anfrage(q, r)` beantwortet weitere Anfragen an den Testserver (true = erledigt), `hintergrund(text)` ändert die Hintergrunddatei.
export async function buehne({ art, programme, arbeit, anfrage = () => false, hintergrund, frist = 420000 }) {
  const A = resolve(arbeit), E = join(A, "erweiterung"), firefox = art === "firefox";
  let fenster = null, fensterAntwort = null, fensterOffen = false;
  const srv = http.createServer((q, r) => {
    r.setHeader("access-control-allow-origin", "*");
    if (q.url === "/fenster") { r.setHeader("content-type", "text/event-stream"); r.write("\n"); fenster = r; fensterOffen = true; q.on("close", () => { if (fenster === r) fensterOffen = false; }); fensterAntwort?.(); return; }
    if (q.url === "/antwort") { let b = ""; q.on("data", d => { b += d; }); q.on("end", () => { r.end(); fensterAntwort?.(JSON.parse(b)); }); return; }
    if (!anfrage(q, r)) seite(q, r);
  });
  await new Promise(r => srv.listen(PORT, "127.0.0.1", r));

  // ---- Testfassung ----
  for (const o of ["profil", "erweiterung"]) rmSync(join(A, o), { recursive: true, force: true });
  mkdirSync(join(A, "profil"), { recursive: true });
  cpSync(fileURLToPath(new URL(`../ausgabe/${art}`, import.meta.url)), E, { recursive: true });
  if (hintergrund) { const d = join(E, firefox ? "hintergrund.js" : "dienst.js"); writeFileSync(d, hintergrund(readFileSync(d, "utf8"))); }
  // SPRACHE=fr: Die Texte dieser Sprache stehen an der Stelle der deutschen, und die Kästen lassen sich ausmessen.
  const sprache = process.env.SPRACHE;
  if (sprache) {
    const texte = readFileSync(join(E, `_locales/${sprache}/messages.json`));
    for (const l of ["de", "en"]) writeFileSync(join(E, `_locales/${l}/messages.json`), texte);
    const d = join(E, "inhalt.js"), q = readFileSync(d, "utf8"), zu = 'attachShadow({ mode: "closed" })';
    if (!q.includes(zu)) throw new Error("Schattenbaum nicht gefunden");
    writeFileSync(d, q.replace(zu, 'attachShadow({ mode: "open" })'));
  }
  // Das Fenster der Erweiterung lässt sich von außen nicht bedienen, deshalb nimmt es in der Testfassung Aufträge an.
  writeFileSync(join(E, "fenster.js"), readFileSync(join(E, "fenster.js"), "utf8") + `
new EventSource("${SEITE}/fenster").onmessage = async m => {
  const [was, wo, wert] = JSON.parse(m.data), e = wo && document.querySelector(wo);
  let r = null;
  if (was === "klick") e.click();
  if (was === "setze") { e.value = wert; e.dispatchEvent(new Event("input")); }
  if (was === "stand") r = (await sende({ was: "stand" }))?.stand;
  if (was === "text") r = document.body.innerText;
  if (was === "speicher") r = JSON.stringify(await (globalThis.browser ?? chrome).storage.local.get());
  fetch("${SEITE}/antwort", { method: "POST", body: JSON.stringify(r) });
};
`);

  // ---- Browser ----
  let prozess, adresse;
  const profil = join(A, "profil"), ende = c => { try { prozess?.kill(); } catch { /* schon beendet */ } srv.closeAllConnections(); srv.close(); setTimeout(() => process.exit(c), 800); };
  setTimeout(() => { console.log("Zeit abgelaufen"); ende(2); }, frist);
  if (firefox) {
    writeFileSync(join(profil, "user.js"), Object.entries({ "app.update.enabled": false, "datareporting.policy.dataSubmissionEnabled": false, "toolkit.telemetry.enabled": false, "browser.shell.checkDefaultBrowser": false,
      "remote.active-protocols": 1, "network.dns.localDomains": NAMEN.join(), "dom.security.https_first": false, "xpinstall.signatures.required": false, "intl.locale.requested": "de", "signon.rememberSignons": false })
      .map(([k, v]) => `user_pref(${JSON.stringify(k)}, ${JSON.stringify(v)});`).join("\n"));
    prozess = spawn(programme[0], ["--headless", "-no-remote", "-profile", profil, "--remote-debugging-port", String(BIDI)], { stdio: "ignore" });
    console.log("Firefox-PID", prozess.pid);
    adresse = `ws://127.0.0.1:${BIDI}/session`;
  } else {
    prozess = spawn(programme[1], [`--port=${BIDI}`, "--disable-build-check", `--log-path=${join(A, "chromedriver.txt")}`], { stdio: "ignore", env: { ...process.env, LANGUAGE: "de" } }); // Chromium nimmt die Sprache aus der Umgebung
    const args = ["--headless=new", "--no-sandbox", "--lang=de", "--window-size=1366,800", "--no-first-run", "--disable-features=LocalNetworkAccessChecks,HttpsUpgrades,HttpsFirstBalancedModeAutoEnable", `--user-data-dir=${profil}`,
      `--load-extension=${E}`, `--host-resolver-rules=${NAMEN.map(n => `MAP ${n} 127.0.0.1`).join(",")}`];
    const wunsch = JSON.stringify({ capabilities: { alwaysMatch: { browserName: "chrome", webSocketUrl: true, "goog:chromeOptions": { binary: programme[0], args, excludeSwitches: ["disable-extensions"],
      prefs: { "credentials_enable_service": false, "intl.accept_languages": "de" } } } } });
    for (let i = 0; i < 40 && !adresse; i++) {
      await warte(500);
      const a = await fetch(`http://127.0.0.1:${BIDI}/session`, { method: "POST", headers: { "content-type": "application/json" }, body: wunsch }).then(r => r.json()).catch(() => null);
      if (a?.value?.error) throw new Error(a.value.message);
      adresse = a?.value?.capabilities.webSocketUrl;
      if (adresse) console.log("Chromium", a.value.capabilities.browserVersion);
    }
  }
  let ws = null;
  for (let i = 0; i < 80 && !ws; i++) { await warte(500); ws = await new Promise(r => { const w = new WebSocket(adresse); w.onopen = () => r(w); w.onerror = () => r(null); }); }
  if (!ws) throw new Error("Browser nicht erreichbar");
  let n = 0; const offen = new Map();
  ws.onmessage = e => { const m = JSON.parse(e.data), o = offen.get(m.id); if (!o) return; offen.delete(m.id); m.type === "error" ? o[1](new Error(`${m.error}: ${m.message}`)) : o[0](m.result); };
  const ruf = (method, params = {}) => new Promise((a, b) => { offen.set(++n, [a, b]); ws.send(JSON.stringify({ id: n, method, params })); });
  const installiere = ordner => ruf("webExtension.install", { extensionData: { type: "path", path: ordner } });
  if (firefox) {
    console.log("Firefox", (await ruf("session.new", { capabilities: {} })).capabilities.browserVersion);
    await installiere(E);
  }
  await warte(1500);
  let c;
  for (let i = 0; i < 20 && !c; i++) { c = (await ruf("browsingContext.getTree")).contexts[0]?.context; if (!c) await warte(500); }

  // ---- Bedienen ----
  const js = async (x, context = c) => { const r = await ruf("script.evaluate", { expression: x, target: { context }, awaitPromise: true, resultOwnership: "none" }); if (r.type === "exception") throw new Error(r.exceptionDetails.text); return r.result?.value; };
  const geheZu = async (url, pause = 1500) => { await ruf("browsingContext.navigate", { context: c, url, wait: "complete" }); await warte(pause); };
  const gehe = (k, pause = 1200) => geheZu(`${SEITE}/${k}`, pause);
  const baum = async () => (await ruf("browsingContext.getTree", { root: c })).contexts[0].children;
  const kinder = async () => (await baum()).map(k => k.context);
  /// Firefox nimmt Eingaben je Rahmen an, Chromium nur über die Hauptseite: Lage des Rahmens dazurechnen.
  const ziel = async (x, y, context) => {
    if (firefox || context === c) return { context, x, y };
    const url = (await baum()).find(k => k.context === context).url;
    const r = JSON.parse(await js(`JSON.stringify((e=>{const r=e.getBoundingClientRect();return [r.x+e.clientLeft,r.y+e.clientTop]})([...document.querySelectorAll("iframe")].find(e=>e.src===${JSON.stringify(url)})))`));
    return { context: c, x: x + r[0], y: y + r[1] };
  };
  const klick = async (x, y, context = c) => {
    const z = await ziel(x, y, context);
    return ruf("input.performActions", { context: z.context, actions: [{ type: "pointer", id: "m", parameters: { pointerType: "mouse" }, actions: [{ type: "pointerMove", x: Math.round(z.x), y: Math.round(z.y) }, { type: "pointerDown", button: 0 }, { type: "pointerUp", button: 0 }] }] });
  };
  const tasteIn = (context, ...t) => ruf("input.performActions", { context: firefox ? context : c, actions: [{ type: "key", id: "k", actions: t.flatMap(v => [{ type: "keyDown", value: v }, { type: "keyUp", value: v }]) }] });
  const taste = (...t) => tasteIn(c, ...t);
  /// In ein Feld klicken und tippen
  const tippeIn = async (wo, text, context = c) => {
    const a = JSON.parse(await js(`JSON.stringify(document.querySelector(${JSON.stringify(wo)}).getBoundingClientRect())`, context));
    await klick(a.x + 15, a.y + a.height / 2, context); await warte(200); await tasteIn(context, ...text);
  };
  const TIEF = `const alle=(w=document)=>[...w.querySelectorAll("*")].flatMap(e=>[e,...(e.shadowRoot?alle(e.shadowRoot):[])]);`;
  const werte = context => js(`(()=>{${TIEF}return alle().filter(e=>e.matches("input,select")).map(e=>e.value).join("|")})()`, context);
  /// Lage der eigenen Elemente der Erweiterung (von außen nur an „popover“ zu erkennen)
  const teile = async context => JSON.parse(await js(`(()=>{${TIEF}return JSON.stringify(alle().filter(e=>e.popover==="manual"&&(${!!sprache}||!e.shadowRoot)&&getComputedStyle(e).display!=="none").map(e=>e.getBoundingClientRect()).map(r=>({x:r.x,y:r.y,w:r.width,h:r.height})))})()`, context));
  const symbole = async context => (await teile(context)).filter(t => t.w === 20), menue = async context => (await teile(context)).find(t => t.w > 200 && t.w <= 300); // in schmalen Rahmen schmaler
  const leiste = async () => (await teile()).find(t => t.w === 440);
  const bild = async k => { const b = await ruf("browsingContext.captureScreenshot", { context: c }); writeFileSync(join(A, `${k}.png`), Buffer.from(b.data, "base64")); };
  /// Den blauen Hauptknopf („Speichern“) der Leiste anklicken, gesucht im Bildschirmfoto: Seine Lage hängt von Schrift und
  /// Sprache ab. → War die Leiste da?
  const bestaetige = async () => {
    const l = await leiste(); if (!l) return false;
    const { data } = await ruf("browsingContext.captureScreenshot", { context: c });
    const [x, y] = JSON.parse(await js(`(async()=>{const b=new Image();b.src="data:image/png;base64,${data}";await b.decode();const k=document.createElement("canvas");k.width=b.width;k.height=b.height;const g=k.getContext("2d");g.drawImage(b,0,0);
      const f=b.width/innerWidth,x0=Math.round(${l.x}*f),w=Math.round(${l.w}*f);
      for(let y=Math.round(${l.y}*f);y<Math.round(${l.y + l.h}*f);y++){const d=g.getImageData(x0,y,w,1).data;for(let x=0,n=0;x<w;x++){n=Math.abs(d[4*x]-47)<4&&Math.abs(d[4*x+1]-95)<4&&Math.abs(d[4*x+2]-208)<4?n+1:0;if(n>=40)return JSON.stringify([(x0+x-20)/f,y/f+5])}}
      return "[0,0]"})()`));
    if (!x) throw new Error("Hauptknopf der Leiste nicht gefunden");
    await klick(x, y); return true;
  };
  /// Auf das i-te Symbol klicken, dann auf die Zeile des Menüs
  const waehle = async (i = 0, context = c, name = "", zeile = 0) => { const s = (await symbole(context))[i]; if (!s) return "kein Symbol"; await klick(s.x + 10, s.y + 10, context); await warte(450); const m = await menue(context); if (name) await bild(name); if (!m) return "kein Menü"; await klick(m.x + 60, m.y + 22 + zeile * 52, context); await warte(700); return "ok"; };

  // ---- Fenster der Erweiterung ----
  const imFenster = (...auftrag) => new Promise(r => { fensterAntwort = r; fenster.write(`data: ${JSON.stringify(auftrag)}\n\n`); });
  const schliesse = async () => { for (const t of (await ruf("browsingContext.getTree")).contexts) if (t.context !== c) await ruf("browsingContext.close", { context: t.context }).catch(() => {}); fensterOffen = false; };
  /// Menüzeile „Anderen Eintrag suchen“ öffnet das Fenster der Erweiterung; `tun` bedient es, danach geht es zu.
  const imSuchfenster = async tun => { for (let i = 0; i < 30 && !fensterOffen; i++) await warte(100); await warte(700); if (!fensterOffen) throw new Error("Fenster der Erweiterung öffnet sich nicht"); const r = await tun(); if (fensterOffen) { fenster.end(); await schliesse(); } return r; };
  const aufFenster = () => new Promise(r => { fensterAntwort = r; });

  let gut = 0, schlecht = 0;
  const ist = (text, wert, soll) => { const ok = JSON.stringify(wert) === JSON.stringify(soll); ok ? gut++ : schlecht++; console.log(`${ok ? "ok    " : "FEHLER"} ${text}${ok ? "" : `\n         ist  ${JSON.stringify(wert)}\n         soll ${JSON.stringify(soll)}`}`); return ok; };
  const spiele = async (faelle, wahl) => {
    for (const k of wahl) { try { await faelle[k](); } catch (e) { schlecht++; console.log(`FEHLER ${k}: ${e.message}`); await bild(`fehler ${k}`).catch(() => {}); } }
    console.log(`${gut} in Ordnung, ${schlecht} Fehler`);
    return schlecht;
  };
  /// Auf langsamen Rechnern ist die Erweiterung nicht sofort bereit: bis zu 30 s auf das erste Symbol warten.
  const bereit = async () => { for (let i = 0; i < 60 && !(await symbole()).length; i++) await warte(500); };
  return { bereit, bestaetige, A, c, ruf, js, gehe, geheZu, kinder, klick, taste, tasteIn, tippeIn, werte, teile, symbole, menue, leiste, bild, waehle, imFenster, imSuchfenster, aufFenster, ist, spiele, ende, installiere };
}
