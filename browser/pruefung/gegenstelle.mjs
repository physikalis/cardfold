// Nachgestelltes Cardfold für die Tests der Erweiterung: gleiche Verschlüsselung, gleiche Antworten wie src/browser.rs
// und src/browser_eigen.rs, aber mit erfundenen Einträgen und ohne Tresor.
import { readFileSync } from "node:fs";
import { createHash } from "node:crypto";
const global = globalThis;
global.self ??= global;
new Function("self", readFileSync(new URL("../erweiterung/nacl.min.js", import.meta.url), "utf8"))(global);
await import("../erweiterung/verbindung.js");
const { b64, unb64, plus1 } = globalThis.CardfoldVerbindung;
const { nacl } = globalThis;

/// Mit allen Zeichen, an denen ein Ausfüllen scheitern könnte
export const ERZEUGT = `Er|zeugt"<&>'\\{}$1`;
export class Gegenstelle {
  constructor(eintraege = []) {
    Object.assign(this, { eintraege, offen: true, laeuft: true, schluessel: new Map(), verknuepft: new Map(), protokoll: [], gesendet: [], fragen: [], gemerkt: new Set(), kpxc: false, hash: createHash("sha256").update("tresor").digest("hex"), zustimmen: true });
  }
  /// Nachricht der Erweiterung → Antwort (oder null)
  empfangen(m) {
    const fehler = nr => ({ action: m.action, errorCode: String(nr), error: `Fehler ${nr}` });
    if (m.action === "change-public-keys") {
      const paar = nacl.box.keyPair();
      this.schluessel.set(m.clientID, { sk: paar.secretKey, pk: unb64(m.publicKey) });
      return { action: m.action, version: "2.7.6", publicKey: b64(paar.publicKey), success: "true", nonce: b64(plus1(unb64(m.nonce))) };
    }
    const k = this.schluessel.get(m.clientID);
    if (!k) return fehler(3);
    const klar = nacl.box.open(unb64(m.message), unb64(m.nonce), k.pk, k.sk);
    if (!klar) return fehler(4);
    const d = JSON.parse(new TextDecoder().decode(klar));
    this.protokoll.push({ ...d, entsperren: m.triggerUnlock === "true" });
    if (m.triggerUnlock === "true" && !this.offen) { this.laeuft = true; }
    const r = this.offen ? this.antwort(d, k) : 1;
    if (typeof r === "number") return fehler(r);
    const nonce = plus1(unb64(m.nonce)), innen = { action: m.action, version: "2.7.6", success: "true", nonce: b64(nonce), ...r };
    return { action: m.action, message: b64(nacl.box(new TextEncoder().encode(JSON.stringify(innen)), nonce, k.pk, k.sk)), nonce: b64(nonce) };
  }
  antwort(d, k) {
    if (d.action === "get-databasehash") return { hash: this.hash };
    if (d.action === "associate") { if (!this.zustimmen) return 6; if (d.key !== b64(k.pk)) return 8; this.verknuepft.set("Test", d.idKey); k.bestaetigt = true; return { hash: this.hash, id: "Test" }; }
    if (d.action === "test-associate") { if (this.verknuepft.get(d.id) !== d.key) return 8; k.bestaetigt = true; return { hash: this.hash, id: d.id }; }
    if (!k.bestaetigt) return 8;
    const basis = h => /^[\d.]+$/.test(h) ? h : h.split(".").slice(-2).join("."), ort = new URL(d.url || "https://x/"), host = ort.hostname;
    const stufe = e => Math.max(0, ...(e.adressen ?? []).map(a => a === host ? 2 : basis(a) === basis(host) ? 1 : 0)), passt = e => stufe(e) > 0;
    const offen = ort.protocol === "http:" && !/^(127\.0\.0\.1|(.+\.)?localhost)$/.test(host), netz = /\.box$|^192\.168\./.test(host);
    const adresse = d.seite && basis(new URL(d.seite).hostname) === basis(host) ? new URL(d.seite).origin : ort.origin;
    const rollen = (e, erlaubt = passt(e)) => Object.keys(e.werte).filter(r => !["password", "otp", "user"].includes(r) || erlaubt).concat(e.kph && erlaubt ? ["kph"] : []);
    const art = e => ["password", "otp"].some(r => rollen(e).includes(r)) ? "anmeldung" : offen ? null : e.werte.number ? "karte" : e.werte.member ? "mitglied" : null;
    const werte = erlaubt => {
      const e = this.eintraege.find(e => e.uuid === d.uuid), will = rollen(e, erlaubt || passt(e)).filter(r => d.rollen.includes(r));
      if (!will.length) return 15;
      return { werte: Object.fromEntries(will.filter(r => r !== "kph").map(r => [r, e.werte[r]])), felder: will.includes("kph") ? e.kph : [], rest: null };
    };
    /// Rückfrage im Cardfold-Fenster
    const frage = text => { this.fragen.push(text); return this.zustimmen; };
    switch (d.action) {
      case "cardfold-liste": return { unsicher: offen, kpxc: this.kpxc, eintraege: this.eintraege.filter(art).map(e => ({ uuid: e.uuid, art: art(e), name: e.name, zusatz: art(e) === "karte" ? "•••• " + e.werte.number.slice(-4) : e.werte.user ?? e.werte.member ?? "", rollen: rollen(e), stufe: stufe(e), stern: false })) };
      case "cardfold-werte":
        if (!offen) return werte(false);
        if (!this.gemerkt.has(ort.origin) && !frage(`http ${ort.origin}`)) return 6;
        if (netz) this.gemerkt.add(ort.origin);
        return werte(false);
      case "cardfold-fremd": return frage(`fremd ${ort.origin}`) ? werte(true) : 6;
      case "cardfold-pruefen": {
        const l = this.eintraege.filter(e => passt(e) && e.werte.password && (!d.user || e.werte.user === d.user));
        if (l.some(e => e.werte.password === d.pass)) return { status: "bekannt" };
        const da = this.eintraege.find(e => d.user && e.werte.user === d.user && e.werte.password === d.pass);
        if (!l.length && da) return { status: "adresse", uuid: da.uuid, name: da.name, adresse };
        return l.length === 1 ? { status: "geaendert", uuid: l[0].uuid, name: l[0].name, user: l[0].werte.user, adresse } : { status: "neu", adresse };
      }
      case "cardfold-suche": return { eintraege: this.eintraege.filter(e => e.werte.password && e.name.toLowerCase().includes(d.text.toLowerCase())).map(e => ({ uuid: e.uuid, name: e.name, zusatz: e.werte.user ?? "", art: "anmeldung", rollen: rollen(e, true), stufe: stufe(e), adresse: e.adressen?.[0] ?? "" })) };
      case "cardfold-adresse": (this.eintraege.find(e => e.uuid === d.uuid).adressen ??= []).push(new URL(adresse).hostname); return {};
      case "generate-password": return { password: ERZEUGT };
      case "set-login": this.gesendet.push(d); return { count: null, entries: null, error: "success", hash: this.hash };
      case "lock-database": this.offen = false; return {};
      default: return 12;
    }
  }
}
