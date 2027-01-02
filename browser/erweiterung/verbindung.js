// Verbindung zu Cardfold: Native Messaging über cardfold-browser.exe, verschlüsselt wie bei KeePassXC-Browser
// (NaCl-Box, Antwort-Nonce = Anfrage-Nonce + 1). Ohne Browser-Schnittstellen, deshalb mit Node prüfbar.
(() => {
  const b64 = b => btoa(String.fromCharCode(...b));
  const unb64 = s => Uint8Array.from(atob(s), c => c.charCodeAt(0));
  const plus1 = n => { const v = Uint8Array.from(n); for (let i = 0; i < v.length; i++) if (++v[i] & 255) break; return v; };
  const zufall = n => crypto.getRandomValues(new Uint8Array(n));

  /// `getrennt`: Die Verbindung riss während der Anfrage ab; ob Cardfold sie noch ausgeführt hat, ist offen.
  class Fehler extends Error { constructor(nr, text, getrennt = false) { super(text || `Fehler ${nr}`); this.nr = nr; this.getrennt = getrennt; } }
  // Nummern wie bei KeePassXC; 5 = keine Verbindung oder keine Antwort
  const ZU = 1, KEIN_SCHLUESSEL = 3, UNLESBAR = 4, KEINE_ANTWORT = 5, NICHT_VERKNUEPFT = 8;

  /// oeffnen() → Port; lies()/schreib(v) = gemerkte Verknüpfungen { Tresorkennung: { id, key } }; signal(aktion) bei Sperren und Entsperren.
  function verbindung({ oeffnen, lies, schreib, signal, nacl = globalThis.nacl }) {
    let port = null, paar = null, kennung = "", gegen = null, tausch = null, bereit = false;
    const offen = new Map();
    let fragt = null, ausSeit = 0;

    const abbrechen = () => { for (const o of [...offen.values()]) o.fertig(new Fehler(KEINE_ANTWORT, "", true)); };
    const trennen = () => { port = null; gegen = null; tausch = null; bereit = false; abbrechen(); };

    function empfangen(m) {
      if (m.action === "database-locked" || m.action === "database-unlocked") {
        bereit = false; ausSeit = 0;
        // Cardfold ist weg, der Vermittler läuft weiter: Auf laufende Anfragen kommt keine Antwort mehr.
        if (m.getrennt) abbrechen();
        signal?.(m.action);
        return;
      }
      // Erfolg gehört zur Nonce; Fehler kommen ohne und gelten der ältesten Anfrage derselben Aktion.
      const o = m.nonce ? offen.get(m.nonce) : [...offen.values()].find(o => o.aktion === m.action);
      if (o) o.fertig(m.errorCode ? new Fehler(+m.errorCode, m.error) : null, m);
    }

    function senden(aktion, nachricht, nonce, frist) {
      if (!port) {
        port = oeffnen();
        const p = port;
        p.onMessage.addListener(m => { if (p === port) empfangen(m); });
        p.onDisconnect.addListener(() => { if (p === port) trennen(); });
      }
      return new Promise((gut, schlecht) => {
        const k = b64(plus1(nonce));
        const uhr = setTimeout(() => o.fertig(new Fehler(KEINE_ANTWORT)), frist);
        const o = { aktion, fertig: (f, m) => { clearTimeout(uhr); offen.delete(k); f ? schlecht(f) : gut(m); } };
        offen.set(k, o);
        try { port.postMessage({ action: aktion, ...nachricht, nonce: b64(nonce), clientID: kennung }); } catch { trennen(); }
      });
    }

    async function schluessel() {
      if (gegen) return;
      tausch ??= (async () => {
        paar = nacl.box.keyPair(); kennung = b64(zufall(24));
        const m = await senden("change-public-keys", { publicKey: b64(paar.publicKey) }, zufall(24), 5000);
        gegen = unb64(m.publicKey);
      })();
      try { await tausch; } finally { tausch = null; }
    }

    /// Eine Anfrage; Ergebnis ist die entschlüsselte Antwort.
    async function anfrage(aktion, daten = {}, { entsperren = false, frist = 8000 } = {}) {
      await schluessel();
      const nonce = zufall(24), klar = new TextEncoder().encode(JSON.stringify({ action: aktion, ...daten }));
      const m = await senden(aktion, { message: b64(nacl.box(klar, nonce, gegen, paar.secretKey)), ...(entsperren && { triggerUnlock: "true" }) }, nonce, frist);
      const t = nacl.box.open(unb64(m.message), unb64(m.nonce), gegen, paar.secretKey);
      if (!t) throw new Fehler(UNLESBAR);
      const r = JSON.parse(new TextDecoder().decode(t));
      if (r.nonce !== m.nonce || r.success !== "true") throw new Fehler(+r.errorCode || UNLESBAR, r.error);
      return r;
    }

    /// „aus“ (Cardfold oder Browser-Anschluss fehlt), „zu“ (gesperrt), „fremd“ (noch nicht verbunden) oder „bereit“
    function stand(entsperren = false) {
      if (bereit) return Promise.resolve("bereit");
      // Viele Seiten fragen zugleich: eine Anfrage für alle; fehlt Cardfold, nicht bei jeder Seite neu suchen.
      if (entsperren) return erfragen(true);
      if (Date.now() - ausSeit < 5000) return Promise.resolve("aus");
      return fragt ??= erfragen(false).finally(() => { fragt = null; });
    }

    async function erfragen(entsperren, nochmal = true) {
      try {
        const alle = await lies();
        const { hash } = await anfrage("get-databasehash", { connectedKeys: Object.keys(alle) }, { entsperren });
        const v = alle[hash];
        if (!v) return "fremd";
        await anfrage("test-associate", { id: v.id, key: v.key });
        bereit = true; ausSeit = 0;
        return "bereit";
      } catch (f) {
        if (f.nr === KEIN_SCHLUESSEL || f.nr === UNLESBAR) { gegen = null; if (nochmal) return erfragen(entsperren, false); } // Schlüssel neu tauschen
        if (f.getrennt && port && nochmal) return erfragen(entsperren, false); // Der Vermittler läuft noch und antwortet sofort.
        if (f.nr === ZU) return "zu";
        if (f.nr === NICHT_VERKNUEPFT) return "fremd";
        ausSeit = Date.now();
        return "aus";
      }
    }

    /// Verbinden; Cardfold fragt den Nutzer. Der Schlüssel der Verknüpfung ist ein öffentlicher, kein Geheimnis.
    async function verknuepfen() {
      const { hash } = await anfrage("get-databasehash", { connectedKeys: [] }, { entsperren: true });
      const key = b64(nacl.box.keyPair().publicKey);
      const r = await anfrage("associate", { key: b64(paar.publicKey), idKey: key }, { frist: 300000 });
      await schreib({ ...await lies(), [r.hash || hash]: { id: r.id, key } });
      bereit = false;
      return erfragen(false);
    }

    /// Warten, bis der Tresor (wieder) bereit ist, höchstens `frist` ms; `entsperren` bittet Cardfold vorher darum.
    async function warten(frist, entsperren = false) {
      const ende = Date.now() + frist;
      for (let s = await stand(entsperren); ; s = await stand()) {
        if (s === "bereit") return true;
        if (s === "fremd" || Date.now() >= ende) return false;
        await new Promise(r => setTimeout(r, 500));
      }
    }

    /// Anfrage an den verknüpften Tresor; wirft, wenn er nicht bereit ist. `wieder`: Reißt die Verbindung ab, so lange (ms)
    /// auf die nächste warten und einmal wiederholen, nur für Anfragen, die nichts ändern.
    async function ruf(aktion, daten, { wieder = 0, ...opt } = {}, nochmal = true) {
      let s = await stand();
      if (wieder && nochmal && (s === "zu" || s === "aus") && await warten(wieder)) s = "bereit";
      if (s !== "bereit") throw Object.assign(new Fehler(ZU), { stand: s });

      // Alle verknüpften Tresore nennen: Cardfold nimmt die davon geöffneten.
      try { return await anfrage(aktion, { ...daten, keys: Object.values(await lies()) }, opt); } catch (f) {
        if ([ZU, KEIN_SCHLUESSEL, UNLESBAR, NICHT_VERKNUEPFT].includes(f.nr)) bereit = false;
        if (!nochmal) throw f;
        if (f.getrennt) { if (!wieder || !await warten(wieder)) throw f; }
        else if ([KEIN_SCHLUESSEL, UNLESBAR].includes(f.nr)) gegen = null;
        else if (f.nr !== NICHT_VERKNUEPFT) throw f; // Nach einem Neustart von Cardfold ist nur die Anmeldung zu erneuern.
        return ruf(aktion, daten, opt, false);
      }
    }

    return { stand, verknuepfen, ruf, warten };
  }

  globalThis.CardfoldVerbindung = { verbindung, Fehler, b64, unb64, plus1 };
})();
