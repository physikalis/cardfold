// Hintergrund der Erweiterung: fragt Cardfold, was auf eine Seite passt, und gibt Werte nur an das Feld weiter, für das
// der Nutzer einen Eintrag gewählt hat. Gemerkt werden auf der Platte nur Verknüpfung, Schalter und „Nie fragen“.
(() => {
  const api = globalThis.browser ?? globalThis.chrome;
  const lager = api.storage.local;
  const FENSTER = api.runtime.getURL("");
  const KARTE = ["number", "exp", "month", "year", "cvv"];
  /// Nach dem Sperren öffnet Cardfold den Tresor erst für die Anfrage: Zeit für die Schlüsselableitung (ms).
  const OEFFNEN = 60000;
  /// So lange auf eine abgerissene Verbindung warten; der Vermittler sucht Cardfold spätestens alle 20 s neu (ms).
  const WIEDER = 25000;

  const cf = globalThis.CardfoldVerbindung.verbindung({
    oeffnen: () => api.runtime.connectNative("de.physikalis.cardfold"),
    lies: async () => (await lager.get({ verknuepft: {} })).verknuepft,
    schreib: verknuepft => lager.set({ verknuepft }),
    signal: () => anTabs({ was: "neu" }),
  });

  const an = (tab, m, frameId) => api.tabs.sendMessage(tab, m, frameId === undefined ? undefined : { frameId }).catch(() => undefined);
  /// Meldung im Hauptfenster der Seite; eingebettete Rahmen sind dafür oft zu klein.
  const sage = (tab, text, dauer = 6000) => an(tab, { was: "hinweis", text, dauer }, 0);
  /// Sichtbare Seiten fragen neu; die übrigen, sobald man zu ihnen wechselt.
  async function anTabs(m) { for (const t of await api.tabs.query({ active: true })) an(t.id, m); }
  const rechner = url => { try { return new URL(url).hostname; } catch { return ""; } };
  const ursprung = url => { try { return new URL(url).origin; } catch { return ""; } };

  /// Adresse der Seite je Tab; eingebettete Rahmen kennen nur ihre eigene.
  const hauptseite = new Map();

  /// Was Cardfold für diese Adresse hat (ohne Werte)
  async function liste(url) {
    const stand = await cf.stand();
    if (stand !== "bereit") return { stand, eintraege: [] };
    try { const { eintraege, kpxc, unsicher } = await cf.ruf("cardfold-liste", { url }, { frist: OEFFNEN }); return { stand, eintraege, kpxc, unsicher }; } catch (f) { return { stand: f.stand ?? (f.nr === 5 ? "aus" : "zu"), eintraege: [] }; }
  }

  // ---- Seite: Rahmen einsammeln und füllen ----

  const sammlung = new Map();
  let nr = 0;
  /// Alle Rahmen des Tabs mit Feldern: { frameId, url, rollen, fokus }
  async function rahmen(tab) {
    const id = ++nr, l = [];
    sammlung.set(id, l);
    an(tab, { was: "melde", id });
    await new Promise(r => setTimeout(r, 200));
    sammlung.delete(id);
    return l.sort((a, b) => b.fokus - a.fokus || a.frameId - b.frameId);
  }

  /// Kartenformular? Ein Karteninhaber allein ist keins.
  const alsKarte = (e, rollen) => e.rollen.includes("number") && rollen.some(r => KARTE.includes(r));
  const fuellbar = (e, rollen) => alsKarte(e, rollen) || ["password", "otp", "user", "member"].some(r => rollen.includes(r) && e.rollen.includes(r)) || (rollen.includes("member") && e.rollen.includes("user"));

  /// Rahmen, die ein Eintrag füllen darf. Karten: alle Rahmen eines Anbieters (Nummer, Ablauf und Prüfnummer stecken bei
  /// Zahlungsdiensten in je einem eigenen); gibt es mehrere Anbieter mit Kartennummer, muss der Nutzer im Feld wählen.
  async function ziele(l, e) {
    const mit = l.filter(r => fuellbar(e, r.rollen));
    if (mit.length && mit.every(r => alsKarte(e, r.rollen))) {
      const nummer = [...new Set(mit.filter(r => r.rollen.includes("number")).map(r => ursprung(r.url)))];
      const wahl = nummer.length === 1 ? nummer[0] : mit[0]?.fokus ? ursprung(mit[0].url) : null;
      return mit.filter(r => ursprung(r.url) === wahl);
    }
    if (e.art === "mitglied") return mit.slice(0, 1);
    for (const r of mit) if ((await liste(r.url)).eintraege.some(x => x.uuid === e.uuid && x.stufe > 0)) return [r];
    return [];
  }

  /// Die übrigen Kartenrahmen desselben Anbieters
  async function uebrige(tab, l, { frameId, url }, e) {
    for (const r of l) if (r.frameId !== frameId && ursprung(r.url) === ursprung(url) && alsKarte(e, r.rollen)) await an(tab, { was: "fuelle", eintrag: e }, r.frameId);
  }

  /// Aus dem Fenster der Erweiterung gewählt → { n, url, passt }
  async function fuellen(tab, e, frame) {
    const l = await rahmen(tab), z = frame === undefined ? await ziele(l, e) : [];
    let n = 0;
    for (const r of z) n += (await an(tab, { was: "fuelle", eintrag: e }, r.frameId)) || 0;
    return z.length || e.art !== "anmeldung" ? { n, passt: true } : fremd(tab, e, l, frame);
  }

  // Einmalige Erlaubnis „Tab Rahmen“ → Eintrag, nur aus dem Fenster der Erweiterung; zustimmen muss der Nutzer in Cardfold.
  const frei = new Map();
  /// Eintrag mit anderer oder ohne Adresse
  async function fremd(tab, e, l, frame) {
    const r = l.find(r => (frame === undefined || r.frameId === frame) && fuellbar(e, r.rollen));
    if (!r) return { n: 0 };
    const passt = (await liste(r.url)).eintraege.some(x => x.uuid === e.uuid && x.stufe > 0), k = `${tab} ${r.frameId}`;
    if (!passt) frei.set(k, e.uuid);
    try { return { n: (await an(tab, { was: "fuelle", eintrag: e }, r.frameId)) || 0, url: r.url, passt }; } finally { frei.delete(k); }
  }

  /// Tastenkürzel: genau eine passende Anmeldung sofort einsetzen, sonst das Menü am Feld öffnen.
  async function kuerzel(tab) {
    const r = (await rahmen(tab))[0];
    if (!r) return;
    const { eintraege } = await liste(r.url);
    const a = eintraege.filter(e => e.art === "anmeldung" && fuellbar(e, r.rollen)), beste = a.filter(e => e.stufe === a[0].stufe);
    an(tab, beste.length === 1 && !r.rollen.some(x => x === "number") ? { was: "fuelle", eintrag: beste[0] } : { was: "menue" }, r.frameId);
  }

  // ---- Speichern anbieten ----

  // Nur im Arbeitsspeicher, je Tab eine; weg nach der Antwort, sonst nach einer Minute, neue Passwörter nach zehn
  const getippt = new Map(), namen = new Map();
  const vergessen = tab => { clearTimeout(getippt.get(tab)?.uhr); getippt.delete(tab); };

  async function angemeldet(tab, url, { user, pass, neues }) {
    vergessen(tab);
    const seite = hauptseite.get(tab), n = namen.get(tab), ende = h => h.split(".").slice(-2).join(".");
    let host = rechner(url);
    if (!user && n && ende(n.host) === ende(host) && Date.now() - n.zeit < 120000) user = n.user;
    const { nie = [], speichern = true } = await lager.get({ nie: [], speichern: true });
    if (!speichern || nie.includes(host) || !pass) return false;
    let p;
    try { p = await cf.ruf("cardfold-pruefen", { url, seite, user, pass }, { frist: OEFFNEN, wieder: WIEDER }); } catch { return false; }
    if (p.adresse) host = rechner(p.adresse);
    if (p.status === "bekannt" || nie.includes(host)) return false;
    vergessen(tab);
    getippt.set(tab, { url, seite, host, user, pass, neues, p, uhr: setTimeout(() => vergessen(tab), neues ? 600000 : 60000) });
    an(tab, { was: "frage" }, 0);
    return true;
  }

  const angebot = (tab, passwortfeld) => {
    const g = getippt.get(tab);
    // Steht dort wieder ein Passwortfeld, ist die Anmeldung wohl misslungen; nach einer Passwortänderung ist das normal.
    return !g || (passwortfeld && !g.neues && !g.fehler) ? null : { host: g.host, user: g.user || g.p.user || "", name: g.p.name || "", status: g.p.status, fehler: !!g.fehler };
  };

  async function antwort(tab, wahl) {
    const g = getippt.get(tab);
    vergessen(tab);
    if (!g) return "fehler";
    if (wahl === "nie") { const { nie } = await lager.get({ nie: [] }); await lager.set({ nie: [...new Set([...nie, g.host])] }); return "weg"; }
    if (wahl !== "ja") return "weg";
    try { await speichere(tab, g); return "gespeichert"; } catch (f) {
      if (f.nr === 6) return "weg";
      // Nichts Getipptes verlieren: Die Seite fragt noch einmal, auch wenn sie inzwischen gewechselt hat.
      if (!getippt.has(tab)) { getippt.set(tab, { ...g, fehler: true, uhr: setTimeout(() => vergessen(tab), 600000) }); an(tab, { was: "frage" }, 0); }
      return "erneut";
    }
  }

  async function speichere(tab, g) {
    const schreibe = () => {
      const url = g.p.adresse || ursprung(g.url);
      return g.p.status === "adresse" ? cf.ruf("cardfold-adresse", { uuid: g.p.uuid, url: g.url, seite: g.seite }, { frist: 300000 })
        : cf.ruf("set-login", { url, submitUrl: url, login: g.user, password: g.pass, ...(g.p.uuid && { uuid: g.p.uuid }) }, { frist: 300000 });
    };
    if (!g.fehler) try { return await schreibe(); } catch (f) { if (!f.getrennt) throw f; }
    // Nach einem Abriss genau einmal wiederholen, und nur, wenn Cardfold die Anmeldung noch nicht hat.
    const frist = g.fehler ? 120000 : WIEDER;
    sage(tab, "speichernWartet", frist + 10000);
    if (!await cf.warten(frist, g.fehler)) throw new globalThis.CardfoldVerbindung.Fehler(1);
    const p = await cf.ruf("cardfold-pruefen", { url: g.url, seite: g.seite, user: g.user, pass: g.pass }, { frist: OEFFNEN });
    if (p.status === "bekannt") return;
    g.p = p;
    if (p.status !== "neu") sage(tab, "inCardfold", 300000);
    await schreibe();
  }

  // ---- Nachrichten ----

  /// Keine Verbindung oder gesperrt: der Seite sagen, woran es liegt; alles andere meldet sie selbst.
  const erklaere = (tab, f) => {
    if (f.nr !== 5 && f.nr !== 1) throw f;
    sage(tab, f.getrennt ? "getrennt" : f.nr === 5 || f.stand === "aus" ? "aus" : f.stand === "fremd" ? "fremd" : "zu");
    return { gemeldet: true };
  };

  /// Aus einer Seite. Welche Seite es ist, sagt der Browser (sender), nicht die Nachricht.
  const seite = {
    liste: async (m, s) => {
      const r = await liste(s.url);
      // Einmal sagen, dass zwei Erweiterungen dasselbe tun
      if (r.kpxc && !(await lager.get({ kpxcGesagt: false })).kpxcGesagt) { await lager.set({ kpxcGesagt: true }); an(s.tab.id, { was: "kpxc" }, 0); }
      return r;
    },
    /// Lange Frist: Bei anderer Adresse und auf unverschlüsselten Seiten fragt Cardfold erst den Nutzer.
    werte: (m, s) => cf.ruf(frei.get(`${s.tab.id} ${s.frameId}`) === m.uuid ? "cardfold-fremd" : "cardfold-werte", { url: s.url, uuid: m.uuid, rollen: m.rollen }, { frist: 300000 }).then(r => ({ werte: r.werte, felder: r.felder }), f => erklaere(s.tab.id, f)),
    /// Nach der Wahl im Feld einer Karte: die übrigen Rahmen desselben Anbieters
    weitere: async (m, s) => uebrige(s.tab.id, await rahmen(s.tab.id), s, m.eintrag),
    /// Ein Rahmen ist zu klein für das Menü: im Hauptfenster zeigen, Wahl zurück an den Rahmen.
    oben: (m, s) => an(s.tab.id, { ...m, was: "auswahl", frameId: s.frameId, seite: rechner(s.url) }, 0),
    gewaehlt: async (m, s) => {
      const l = await rahmen(s.tab.id), r = s.frameId === 0 && l.find(r => r.frameId === m.frameId);
      if (!r) return 0;
      const n = await an(s.tab.id, { was: "fuelle", eintrag: m.eintrag }, r.frameId);
      if (alsKarte(m.eintrag, r.rollen)) await uebrige(s.tab.id, l, r, m.eintrag);
      return n;
    },
    erzeuge: (m, s) => cf.ruf("generate-password", {}, { wieder: 3000 }).then(r => ({ password: r.password }), f => erklaere(s.tab.id, f)),
    suchfenster: (m, s) => api.windows.create({ url: `${FENSTER}fenster.html?tab=${s.tab.id}&frame=${s.frameId}`, type: "popup", width: 380, height: 620 }).then(() => true),
    entsperren: () => cf.stand(true),
    verknuepfen: (m, s) => cf.verknuepfen().catch(f => erklaere(s.tab.id, f)),
    felder: (m, s) => { sammlung.get(m.id)?.push({ frameId: s.frameId, url: s.url, rollen: m.rollen, fokus: !!m.fokus }); },
    benutzer: (m, s) => { namen.set(s.tab.id, { host: rechner(s.url), user: String(m.user).slice(0, 200), zeit: Date.now() }); },
    angemeldet: (m, s) => angemeldet(s.tab.id, s.url, m),
    angebot: (m, s) => { if (s.frameId === 0) hauptseite.set(s.tab.id, s.url); return angebot(s.tab.id, m.passwortfeld); },
    antwort: (m, s) => antwort(s.tab.id, m.wahl),
  };

  /// Aus dem Menü des Symbolleistenknopfs
  const fenster = {
    stand: async m => {
      const l = await rahmen(m.tab), oben = l.find(r => r.frameId === 0), alle = new Map();
      let stand = await cf.stand(), kpxc = false, unsicher = false;
      for (const url of new Set([...(oben ? [oben.url] : []), ...l.map(r => r.url), ...(m.url ? [m.url] : [])])) {
        const a = await liste(url);
        stand = a.stand; kpxc ||= !!a.kpxc; unsicher ||= !!a.unsicher;
        for (const e of a.eintraege) if (e.art !== "anmeldung" || !alle.has(e.uuid)) alle.set(e.uuid, e);
      }
      const url = l.find(r => r.rollen.some(x => ["password", "otp", "user"].includes(x)))?.url ?? oben?.url ?? "";
      const eintraege = [...alle.values()].map(e => ({ ...e, geht: l.some(r => fuellbar(e, r.rollen)) }));
      return { stand, url, seite: rechner(url), eintraege, kpxc, unsicher, felder: l.length > 0 };
    },
    fuellen: m => fuellen(m.tab, m.eintrag, m.frame),
    suche: m => cf.ruf("cardfold-suche", { text: m.text, url: m.url }, { frist: OEFFNEN }).then(r => r.eintraege),
    adresse: m => cf.ruf("cardfold-adresse", { uuid: m.uuid, url: m.url, seite: hauptseite.get(m.tab) }, { frist: 300000 }).then(() => { anTabs({ was: "neu" }); return true; }),
    entsperren: () => cf.stand(true),
    verknuepfen: () => cf.verknuepfen(),
    sperren: () => cf.ruf("lock-database", {}).then(() => true),
  };

  api.runtime.onMessage.addListener((m, s, zurueck) => {
    if (s.id !== api.runtime.id) return false;
    const tun = (s.url?.startsWith(FENSTER) ? fenster : s.tab ? seite : {})[m?.was];
    if (!tun) return false;
    Promise.resolve().then(() => tun(m, s)).then(r => zurueck(r ?? null), f => zurueck({ fehler: f.nr ?? 0, getrennt: !!f.getrennt }));
    return true;
  });
  api.commands.onCommand.addListener(async (k, tab) => {
    const id = tab?.id ?? (await api.tabs.query({ active: true, currentWindow: true }))[0]?.id;
    if (k === "ausfuellen" && id !== undefined) kuerzel(id);
  });
  api.tabs.onRemoved.addListener(tab => { vergessen(tab); namen.delete(tab); hauptseite.delete(tab); });
})();
