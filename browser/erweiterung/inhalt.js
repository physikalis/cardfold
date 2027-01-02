// In der Seite: Symbol in erkannten Feldern, Auswahlmenü, Einsetzen nach Klick und Speicherfrage.
// Felderkennung und Ausfüllen kommen unverändert aus ios/safari/seite (browser/bauen.mjs setzt zusammen).
(() => {
  // Rahmen ohne eigenen Ursprung (sandbox) geben fremden Inhalt unter bekannter Adresse aus: gar nicht erst anbieten.
  if (globalThis.origin === "null") return;
  const api = globalThis.browser ?? globalThis.chrome;
  const t = (k, ...a) => api.i18n.getMessage(k, a);
  const sende = async m => { try { return await api.runtime.sendMessage(m); } catch { return null; } };
  const KARTE = ["number", "exp", "month", "year", "cvv"];
  const hat = (l, ...x) => x.some(r => l.includes(r));

  // ---- Neue Passwörter: eigene Rolle „neu“, damit nie das alte hineinkommt und beide Felder dasselbe bekommen ----

  const erkennung = globalThis.CardfoldFelder;
  const NEU = /new|neu|nuev/, WIEDERHOLT = /confirm|repeat|retype|re-?enter|again|verif|wiederh|best(ä|ae)tig|repet|repit|pass(wor[dt])?_?-?2/, ALT = /current|old|(^|[^a-z])alt|aktuell|bisher|actual|anterior/;
  const acs = f => (f.ac || "").toLowerCase().split(/\s+/);
  function neuePasswoerter(felder) {
    const wort = i => [felder[i].id, felder[i].name, felder[i].label, felder[i].hinweis].join(" ").toLowerCase();
    const pw = felder.map((f, i) => i).filter(i => acs(felder[i]).includes("new-password") || (felder[i].typ === "password" && erkennung.zuordnen([{ ...felder[i] }])[0] === "password"));
    const alt = pw.find(i => acs(felder[i]).includes("current-password") || ALT.test(wort(i)));
    const ist = i => i !== alt && (acs(felder[i]).includes("new-password") || NEU.test(wort(i)) || (pw.length > 1 && WIEDERHOLT.test(wort(i))));
    let erstes = pw.findIndex(ist);
    if (erstes < 0) erstes = pw.length === 2 && alt === undefined ? 0 : pw.length > 2 ? 1 : pw.length;
    // „Passwort“ vor „Passwort bestätigen“ ist auch ein neues.
    else if (erstes > 0 && alt === undefined && WIEDERHOLT.test(wort(pw[erstes])) && !NEU.test(wort(pw[erstes]))) erstes--;
    return pw.slice(erstes).filter(i => i !== alt);
  }
  globalThis.CardfoldFelder = { ...erkennung, zuordnen: felder => {
    const neu = neuePasswoerter(felder), alt = felder.some((f, i) => f.typ === "password" && !neu.includes(i));
    // Ohne altes Passwort gilt das erste neue bei der Suche nach dem Benutzernamen als Passwortfeld.
    const rollen = erkennung.zuordnen(felder.map((f, i) => neu.includes(i) ? { ...f, ac: i === neu[0] && !alt ? "current-password" : "new-password" } : f));
    return rollen.map((r, i) => neu.includes(i) ? "neu" : r);
  } };

  // ---- Felder je Formular ----

  const alleFelder = globalThis.CardfoldSichtbareFelder;
  /// Nur die Felder eines Formulars. Gibt es außerhalb weitere, steht ein leeres Feld für sie, damit „einziges Feld der
  /// Seite“ richtig erkannt wird.
  function teil(a, form) {
    const i = a.elemente.map((_, i) => i).filter(i => a.elemente[i].form === form);
    const mehr = a.felder.some((f, k) => !i.includes(k) && f.typ !== "search" && f.typ !== "select");
    return { elemente: [...i.map(i => a.elemente[i]), ...(mehr ? [{ value: "", form }] : [])], felder: [...i.map(i => a.felder[i]), ...(mehr ? [{ typ: "text" }] : [])] };
  }
  function gruppen() {
    const a = alleFelder();
    return [...new Set(a.elemente.map(e => e.form))].map(form => { const g = { form, ...teil(a, form) }; return { ...g, rollen: globalThis.CardfoldFelder.zuordnen(g.felder) }; });
  }
  /// Bei der Kontoerstellung darf auch das Passwort eines schon angelegten Eintrags hinein, beim Ändern nicht.
  const neuAusEintrag = g => g.rollen.includes("neu") && !g.rollen.includes("password");
  const rollenVon = g => [...new Set([...g.rollen.filter(Boolean), ...(neuAusEintrag(g) ? ["password"] : [])])];
  /// Das Formular mit dem Fokus, sonst das wichtigste
  function beste(geht = () => true) {
    const wert = g => { const r = rollenVon(g); return (g.elemente.includes(tief()) ? 100 : 0) + (r.includes("password") ? 8 : 0) + (r.includes("otp") ? 6 : 0) + (r.includes("number") ? 4 : 0) + r.length; };
    return gruppen().filter(g => rollenVon(g).length && geht(rollenVon(g))).sort((a, b) => wert(b) - wert(a))[0];
  }
  const tief = () => { let e = document.activeElement; while (e?.shadowRoot?.activeElement) e = e.shadowRoot.activeElement; return e; };
  /// Führt `tun` aus, während die gemeinsamen Funktionen nur dieses Formular sehen.
  function nur(form, tun) {
    globalThis.CardfoldSichtbareFelder = () => teil(alleFelder(), form);
    try { return tun(); } finally { globalThis.CardfoldSichtbareFelder = alleFelder; }
  }

  // ---- Einsetzen ----

  const schlicht = s => (s || "").toLowerCase().replace(/[^a-z0-9äöüßáéíóúñ]/g, "");
  /// Hat der Hintergrund den Grund schon genannt (keine Verbindung, gesperrt)?
  let gemeldet = false;
  async function einsetzen(g, eintrag) {
    gemeldet = false;
    const rollen = rollenVon(g).map(r => r === "month" || r === "year" ? "exp" : r);
    const konto = eintrag.art === "anmeldung", kennung = hat(rollen, "user", "member");
    const a = await sende({ was: "werte", uuid: eintrag.uuid, rollen: [...new Set([...rollen, ...(kennung ? ["member"] : []), ...(konto ? ["kph"] : []), ...(konto && kennung ? ["user"] : [])])] });
    if (!a?.werte) { gemeldet = !!a?.gemeldet; return 0; }
    const eigene = globalThis.CardfoldFelder, werte = { ...a.werte };
    // Anmeldung in zwei Schritten mit der Kundennummer als Kennung
    if (konto && !werte.member && werte.user) werte.member = werte.user;
    if (neuAusEintrag(g)) werte.neu = werte.password;
    // Zusatzfelder „KPH: Name“ gehören in das sonst nicht erkannte Feld gleichen Namens.
    const zusatz = f => (a.felder || []).findIndex(z => schlicht(z.name) && [f.name, f.id, f.label, f.hinweis].some(x => schlicht(x) === schlicht(z.name)));
    (a.felder || []).forEach((z, i) => { werte[`kph${i}`] = z.wert; });
    globalThis.CardfoldFelder = { ...eigene,
      zuordnen: felder => {
        // Ohne sie zuordnen, sonst gälte ein Zusatzfeld vor dem Passwort als Benutzername.
        const z = felder.map(zusatz), uebrig = felder.filter((f, i) => z[i] < 0), rollen = eigene.zuordnen(uebrig);
        return felder.map((f, i) => z[i] < 0 ? rollen[uebrig.indexOf(f)] : `kph${z[i]}`);
      },
      wertFuer: (r, f, w) => r.startsWith("kph") ? w[r] : eigene.wertFuer(r, f, w) };
    let n = 0;
    try { n = nur(g.form, () => globalThis.CardfoldAusfuellen(werte, location.hostname)); } finally { globalThis.CardfoldFelder = eigene; }
    // Cursor ins letzte gefüllte Feld, damit Enter genügt
    if (n) g.elemente.filter((e, i) => g.rollen[i] && e.value).at(-1)?.focus();
    return n;
  }

  let erzeugt = "";
  async function erzeuge(g) {
    zu();
    const a = await sende({ was: "erzeuge" });
    if (!a?.password) { if (!a?.gemeldet) meldung(t("nichtsGefuellt")); return; }
    const laenge = Math.min(...g.felder.filter((f, i) => g.rollen[i] === "neu" && f.laenge > 0).map(f => f.laenge), a.password.length);
    erzeugt = a.password.slice(0, laenge);
    if (!nur(g.form, () => globalThis.CardfoldAusfuellen({ neu: erzeugt }, location.hostname))) meldung(t("nichtsGefuellt"));
  }

  // ---- Zeichnen: eigene Elemente in geschlossenem Schattenbaum, oberste Ebene, Aussehen nur über Eigenschaften ----

  const eigene = new WeakSet();
  const el = (name, stil = {}, ...kinder) => { const e = document.createElement(name); Object.assign(e.style, stil); e.append(...kinder); return e; };
  /// Ein offener modaler Dialog sperrt alles außerhalb, deshalb dort hinein.
  const ort = e => { for (let x = e; x; x = x.parentNode || x.host) if (x.localName === "dialog" && x.matches(":modal")) return x; return document.documentElement; };
  function huelle(bei, stil) {
    const h = el("div"), w = h.attachShadow({ mode: "closed" });
    eigene.add(h);
    h.setAttribute("popover", "manual");
    for (const [k, v] of Object.entries({ all: "initial", display: "block", position: "fixed", inset: "auto", margin: "0", padding: "0", border: "0", background: "transparent", overflow: "visible", "color-scheme": "light dark", ...stil })) h.style.setProperty(k, v, "important");
    ort(bei).append(h);
    h.showPopover?.();
    return { h, w, weg: () => h.remove() };
  }
  const setz = (h, x, y) => { h.style.setProperty("left", `${Math.round(x)}px`, "important"); h.style.setProperty("top", `${Math.round(y)}px`, "important"); };

  /// Bewacht ein offenes Menü: Eine Seite könnte es durchsichtig machen oder etwas darüberlegen, damit man ahnungslos
  /// hineinklickt. Deshalb kommt es immer wieder nach oben, und danach zählt eine Viertelsekunde lang kein Klick.
  function wache(h) {
    let seit = performance.now();
    const hoch = () => { if (h.isConnected) { h.hidePopover(); h.showPopover(); } };
    const stoerung = ev => { if (ev.type === "fullscreenchange" || (ev.newState === "open" && !eigene.has(ev.target))) { seit = performance.now(); queueMicrotask(hoch); } };
    const arten = ["beforetoggle", "toggle", "fullscreenchange"];
    for (const n of arten) addEventListener(n, stoerung, true);
    const uhr = setInterval(hoch, 200);
    return {
      aus: () => { clearInterval(uhr); for (const n of arten) removeEventListener(n, stoerung, true); },
      echt: ev => {
        if (!ev.isTrusted || performance.now() - seit < 250) return false;
        for (let x = h; x; x = x.parentElement) {
          const s = getComputedStyle(x);
          if (s.opacity !== "1" || s.filter !== "none" || s.maskImage !== "none" || s.clipPath !== "none") return false;
          if (x === h && (s.visibility !== "visible" || s.transform !== "none" || s.scale !== "none" || s.mixBlendMode !== "normal")) return false;
        }
        return ev.type !== "click" || ev.detail === 0 || h.getRootNode().elementFromPoint(ev.clientX, ev.clientY) === h;
      },
    };
  }

  const dunkel = matchMedia("(prefers-color-scheme: dark)");
  const farben = () => dunkel.matches ? { grund: "#26282d", text: "#f1f1f4", neben: "#b4b7c0", linie: "#43464e", hell: "#383b43" } : { grund: "#ffffff", text: "#1c1d21", neben: "#5d616b", linie: "#d5d8df", hell: "#eef1f8" };
  const SCHRIFT = { font: "14px/1.35 system-ui, 'Segoe UI', sans-serif" };
  function karteSymbol(px, farbe) {
    const ns = "http://www.w3.org/2000/svg", s = document.createElementNS(ns, "svg");
    for (const [k, v] of Object.entries({ viewBox: "0 0 24 24", width: px, height: px })) s.setAttribute(k, v);
    for (const a of [{ x: 2, y: 5, width: 20, height: 14, rx: 2.6, fill: farbe }, { x: 2, y: 8.4, width: 20, height: 2.8, fill: "#fff" }, { x: 5, y: 14, width: 7, height: 1.8, rx: 0.9, fill: "#fff" }]) {
      const r = document.createElementNS(ns, "rect");
      for (const [k, v] of Object.entries(a)) r.setAttribute(k, v);
      s.append(r);
    }
    s.style.display = "block";
    return s;
  }

  // ---- Symbole in den Feldern ----

  let daten = { stand: "aus", eintraege: [] }, symbole = [], zeigen = true;
  const passt = (e, rollen) => (e.rollen.includes("number") && hat(rollen, ...KARTE)) || ["password", "otp", "user", "member"].some(r => rollen.includes(r) && e.rollen.includes(r)) || (rollen.includes("member") && e.rollen.includes("user"));
  const angebotFuer = g => daten.eintraege.filter(e => passt(e, rollenVon(g)));

  function braucht(g, i) {
    const r = g.rollen[i], alle = rollenVon(g);
    if (!r || g.felder[i].typ === "select" || (g.felder[i].stellen && g.felder[i].stelle < g.felder[i].stellen - 1)) return false;
    if (r === "password" || r === "otp" || r === "neu") return true;
    if (r === "holder" && !hat(alle, ...KARTE)) return false;
    if (r === "holder" || KARTE.includes(r)) return daten.eintraege.some(e => e.rollen.includes("number"));
    if (r === "user") return alle.includes("password") || daten.eintraege.some(e => e.art === "anmeldung");
    return angebotFuer(g).length > 0;
  }

  function zeichne(gr) {
    const soll = new Map();
    if (zeigen && daten.stand !== "aus") for (const g of gr) g.elemente.forEach((e, i) => { if (braucht(g, i)) soll.set(e, { g, kaestchen: !!g.felder[i].stellen }); });
    symbole = symbole.filter(s => (soll.has(s.e) && s.h.isConnected && ort(s.e) === s.h.parentNode) || (s.weg(), false));
    for (const [e, { kaestchen }] of soll) {
      if (symbole.some(s => s.e === e)) continue;
      const { h, w, weg } = huelle(e, { width: "20px", height: "20px", cursor: "pointer" });
      const k = el("div", { width: "20px", height: "20px" });
      k.title = t("symbol");
      w.append(k);
      const s = { e, h, k, weg, kaestchen, farbe: "" };
      k.addEventListener("mousedown", ev => ev.preventDefault()); // Fokus bleibt im Feld
      k.addEventListener("click", ev => { ev.stopPropagation(); if (ev.isTrusted) menue(e); });
      symbole.push(s);
    }
    lege();
  }

  function lege() {
    const farbe = daten.stand === "bereit" ? "#2f5fd0" : "#8b8f99";
    for (const s of symbole) {
      const r = s.e.getBoundingClientRect(), y = r.top + (r.height - 20) / 2;
      if (s.farbe !== farbe) { s.farbe = farbe; s.k.replaceChildren(karteSymbol(20, farbe)); }
      const mitte = document.elementsFromPoint(r.left + Math.min(12, r.width / 2), r.top + r.height / 2).find(x => !eigene.has(x));
      const frei = s.e.isConnected && r.width > 20 && mitte && (mitte === s.e || mitte.contains(s.e) || mitte.shadowRoot?.contains(s.e) || s.e.labels && [...s.e.labels].some(l => l.contains(mitte)));
      s.h.style.setProperty("display", frei ? "block" : "none", "important");
      if (!frei) continue;
      let x = s.kaestchen ? r.right + 6 : r.right - 26, oben = y;
      // Neben dem letzten Ziffernkästchen; steht dort schon etwas, darüber
      if (s.kaestchen) {
        const da = document.elementsFromPoint(x + 10, y + 10).find(x => !eigene.has(x));
        if (!da || !da.contains(s.e)) { x = r.right - 20; oben = r.top >= 24 ? r.top - 23 : r.bottom + 3; }
      }
      // Steht dort schon etwas (Knopf „Passwort anzeigen“, Symbol einer anderen Erweiterung), nach links bis zur freien
      // Stelle. Die Lage des Hindernisses selbst hilft nicht: In einem Schattenbaum ist nur dessen Träger zu sehen.
      else {
        const belegt = p => { const da = document.elementsFromPoint(p, y + 10).find(e => !eigene.has(e)); return da && da !== s.e && !da.contains(s.e) && !da.shadowRoot?.contains(s.e); };
        for (let p = x; p > r.left + r.width / 2; p -= 4) if (![p - 2, p + 10, p + 22].some(belegt)) { x = p; break; }
      }
      setz(s.h, x, oben);
    }
  }

  // ---- Auswahlmenü ----

  let menu = null;
  const zu = () => { menu?.weg(); menu = null; };

  /// Menü mit Zeilen [Titel, Zusatz, tun] am Feld bzw. ohne Feld oben rechts
  function oeffne(feld, zeilen, hinweise, kopf) {
    zu();
    const f = farben(), { h, w, weg } = huelle(feld || document.documentElement, {}), waechter = wache(h);
    const box = el("div", { ...SCHRIFT, background: f.grund, color: f.text, border: `1px solid ${f.linie}`, borderRadius: "10px", boxShadow: "0 6px 24px rgba(0,0,0,.28)", padding: "6px", width: "300px", maxWidth: "calc(100vw - 8px)", maxHeight: "min(320px, calc(100vh - 8px))", overflowY: "auto", boxSizing: "border-box" });
    w.append(box);
    const waehle = i => menu.zeilen.forEach((z, k) => { z.knopf.style.background = k === i ? f.hell : "transparent"; if (k === i) { menu.i = i; z.knopf.scrollIntoView({ block: "nearest" }); } });
    menu = { feld, h, waehle, echt: waechter.echt, weg: () => { waechter.aus(); weg(); }, zeilen: [], i: -1 };
    const hinweis = text => box.append(el("div", { padding: "7px 9px", color: f.neben, fontSize: "13px" }, text));
    if (kopf) hinweis(kopf);
    for (const [titel, neben, tun] of zeilen) {
      const k = el("div", { padding: "7px 9px", borderRadius: "7px", cursor: "pointer" }, el("div", { fontWeight: "600", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }, titel));
      if (neben) k.append(el("div", { color: f.neben, fontSize: "12px", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }, neben));
      const nummer = menu.zeilen.push({ knopf: k, tun }) - 1;
      k.addEventListener("mousedown", ev => ev.preventDefault());
      k.addEventListener("pointerenter", () => menu && waehle(nummer));
      k.addEventListener("click", ev => { ev.stopPropagation(); if (menu?.echt(ev)) tun(); });
      box.append(k);
    }
    hinweise.forEach(hinweis);
    const m = box.getBoundingClientRect();
    if (feld) {
      const r = feld.getBoundingClientRect(), y = r.bottom + m.height + 6 <= innerHeight ? r.bottom + 4 : r.top > m.height + 6 ? r.top - m.height - 4 : Math.max(4, innerHeight - m.height - 4);
      setz(h, Math.max(4, Math.min(r.left, innerWidth - m.width - 4)), y);
    } else setz(h, innerWidth - m.width - 16, 16);
    if (zeilen.length) waehle(0);
    return m.height;
  }

  const danach = async m => { zu(); await sende(m); pruefe(true); };
  const zeilenFuer = ({ stand, eintraege }, mitCode, tun) => stand === "zu" ? [[t("entsperren"), t("entsperrenText"), () => danach({ was: "entsperren" })]]
    : stand === "fremd" ? [[t("verbinden"), t("verbindenText"), () => danach({ was: "verknuepfen" })]]
    : eintraege.map(e => [e.name || t("ohneTitel"), [e.zusatz, mitCode && e.rollen.includes("otp") ? t("mitCode") : ""].filter(Boolean).join(" · "), () => tun(e)]);

  async function menue(feld) {
    if (menu?.feld === feld) return zu();
    const g = gruppen().find(g => g.elemente.includes(feld));
    if (!g) return zu();
    const rollen = rollenVon(g), karte = hat(rollen, ...KARTE), eintraege = angebotFuer(g), d = { stand: daten.stand, eintraege }, mitCode = rollen.includes("otp");
    const zeilen = zeilenFuer(d, mitCode, e => waehleEintrag(g, e));
    if (d.stand === "bereit" && hat(rollen, "password", "otp", "user")) {
      if (g.rollen.includes("neu")) zeilen.push([t("erzeugen"), t("erzeugenText"), () => erzeuge(g)]);
      zeilen.push([t("andererEintrag"), eintraege.length ? "" : t("keinEintrag", location.hostname), () => { zu(); sende({ was: "suchfenster" }); }]);
    }
    // Zahlungsdienste zeigen jedes Feld in einem eigenen, kaum feldhohen Rahmen: Dort hat das Menü nur im Fenster darüber Platz.
    if ((eintraege.length || d.stand !== "bereit") && top !== self && zeilen.length * 50 + 20 > innerHeight && await sende({ was: "oben", ...d, mitCode })) return zu();
    oeffne(feld, zeilen, zeilen.length ? [] : [karte ? t("keineKarte") : t("keinEintrag", location.hostname)], daten.unsicher ? t("unverschluesselt", location.origin) : "");
  }

  async function waehleEintrag(g, e) {
    zu();
    const n = await einsetzen(g, e);
    if (e.rollen.includes("number") && hat(rollenVon(g), ...KARTE)) sende({ was: "weitere", eintrag: e });
    if (!n && !gemeldet) meldung(t("nichtsGefuellt"));
  }

  addEventListener("keydown", ev => {
    if (!menu || !ev.isTrusted) return;
    const n = menu.zeilen.length, tun = { Escape: zu, ArrowDown: () => n && menu.waehle((menu.i + 1) % n), ArrowUp: () => n && menu.waehle((menu.i + n - 1) % n),
      Enter: () => { const z = menu.zeilen[menu.i]; if (z && menu.echt(ev)) z.tun(); } }[ev.key];
    if (!tun) return;
    ev.preventDefault(); ev.stopImmediatePropagation();
    tun();
  }, true);
  addEventListener("pointerdown", ev => { if (menu && !ev.composedPath().includes(menu.h) && !symbole.some(s => ev.composedPath().includes(s.h))) zu(); }, true);

  // ---- Meldung und Speicherfrage ----

  let leiste = null;
  function kasten(text, knoepfe = [], dauer = 0) {
    leiste?.weg();
    const f = farben(), { h, w, weg } = huelle(document.documentElement, { right: "16px", top: "16px" }), waechter = wache(h);
    const zeile = el("div", { display: "flex", gap: "8px", justifyContent: "flex-end", flexWrap: "wrap", marginTop: knoepfe.length ? "12px" : "0" });
    for (const [titel, tun, haupt] of knoepfe) {
      const k = el("button", { ...SCHRIFT, fontWeight: "600", padding: "6px 12px", whiteSpace: "nowrap", borderRadius: "8px", cursor: "pointer", border: `1px solid ${haupt ? "#2f5fd0" : f.linie}`, background: haupt ? "#2f5fd0" : "transparent", color: haupt ? "#fff" : f.text }, titel);
      k.type = "button";
      k.addEventListener("click", ev => { ev.stopPropagation(); if (waechter.echt(ev)) tun(); });
      zeile.append(k);
    }
    w.append(el("div", { ...SCHRIFT, background: f.grund, color: f.text, border: `1px solid ${f.linie}`, borderRadius: "12px", boxShadow: "0 8px 30px rgba(0,0,0,.3)", padding: "14px 16px", width: "440px", maxWidth: "calc(100vw - 32px)", boxSizing: "border-box" },
      el("div", { display: "flex", gap: "10px", alignItems: "flex-start" }, karteSymbol(22, "#2f5fd0"), el("div", { flex: "1", overflowWrap: "anywhere" }, text)), zeile));
    const meine = { weg: () => { waechter.aus(); weg(); } };
    leiste = meine;
    if (dauer) setTimeout(() => { if (leiste === meine) { meine.weg(); leiste = null; } }, dauer);
  }
  const meldung = text => kasten(text, [], 4000);

  let getippt = null;
  async function frage() {
    // „Passwort anzeigen“ macht aus dem Feld ein Textfeld; solange es dasteht, ist nichts abgeschickt.
    const a = await sende({ was: "angebot", passwortfeld: !!getippt?.getClientRects().length || gruppen().some(g => hat(g.rollen, "password", "neu")) });
    if (!a?.host) return !!a;
    const antworte = async wahl => {
      if (wahl === "ja" && a.status !== "neu") kasten(t("inCardfold"));
      else { leiste?.weg(); leiste = null; }
      const r = await sende({ was: "antwort", wahl });
      if (r === "gespeichert") meldung(t("gespeichert")); else if (r === "fehler") meldung(t("nichtGespeichert")); else if (r !== "erneut") { leiste?.weg(); leiste = null; }
    };
    if (a.fehler) { kasten(t("nichtGespeichert"), [[t("speichern"), () => antworte("ja"), true], [t("nichtJetzt"), () => antworte("nein")]]); return true; }
    kasten(a.status === "adresse" ? t("adresseFrage", a.host, a.name) : a.status === "geaendert" ? t("aendernFrage", a.name, a.user || "–") : a.user ? t("speichernFrage", a.host, a.user) : t("speichernFrageOhne", a.host), [
      [t(a.status === "adresse" ? "hinzufuegen" : "speichern"), () => antworte("ja"), true], [t("nichtJetzt"), () => antworte("nein")], [t("nie"), () => antworte("nie")]]);
    return true;
  }

  /// Warten, dass das Passwortfeld verschwindet; der Hintergrund vergisst die Eingabe nach einer bzw. zehn Minuten.
  let uhr = 0;
  function frageBald() {
    clearInterval(uhr);
    let n = 0;
    const meine = uhr = setInterval(async () => { if (++n > 600 || (await frage() && leiste)) clearInterval(meine); }, 1000);
  }

  const passwortfeld = form => { const a = alleFelder(); return a.elemente.find((e, i) => e.form === form && a.felder[i].typ === "password") ?? null; };
  let zuletzt = 0;
  /// Abgeschickt (oder es sieht danach aus): Eingetipptes an den Hintergrund; gefragt wird erst, wenn das Passwortfeld weg ist.
  function abgeschickt(form, sicher = false, knopf = false) {
    if ((Date.now() - zuletzt < 300 && !sicher) || daten.stand !== "bereit") return;
    const a = nur(form, () => globalThis.CardfoldAuslesen(location.hostname));
    if (!a?.pass) {
      const g = gruppen().find(g => g.form === form), i = g?.rollen.indexOf("user") ?? -1;
      if (i >= 0 && g.elemente[i].value) sende({ was: "benutzer", user: g.elemente[i].value.trim() });
      return;
    }
    zuletzt = Date.now();
    getippt = passwortfeld(form);
    const g = gruppen().find(g => g.form === form), neu = g.elemente.filter((e, i) => g.rollen[i] === "neu").map(e => e.value), eigenes = !!erzeugt && a.pass === erzeugt;
    // Ist KeePassXC-Browser auch da, fragt nur der; ein selbst erzeugtes Passwort geht trotzdem nie verloren.
    if (daten.kpxc && !eigenes) return;
    sende({ was: "angemeldet", user: a.user, pass: a.pass, neues: eigenes || ((sicher || knopf) && neu.length > 0 && neu.every(w => w === a.pass)) });
  }
  addEventListener("submit", ev => { if (ev.isTrusted) abgeschickt(ev.target, true); }, true);
  addEventListener("keydown", ev => { const e = ev.composedPath()[0]; if (ev.isTrusted && ev.key === "Enter" && !menu && e?.localName === "input") abgeschickt(e.form); }, true);
  addEventListener("click", ev => {
    if (!ev.isTrusted) return;
    const k = ev.composedPath().find(e => e.matches?.("button, input[type=submit], input[type=button], [role=button]"));
    if (k) abgeschickt(k.form ?? null, false, k.type === "submit");
  }, true);

  // ---- Seite beobachten ----

  let wartet = 0, gefragt = false, letzteRollen = "", stumm = 0;
  async function pruefe(neu = false) {
    if (document.visibilityState === "hidden") return;
    const gr = gruppen(), rollen = gr.map(g => rollenVon(g).join()).join("|");
    if (!rollen.replaceAll("|", "")) { zeichne([]); letzteRollen = ""; return; }
    if (neu || !gefragt || rollen !== letzteRollen) {
      letzteRollen = rollen; gefragt = true;
      const d = await sende({ was: "liste" });
      if (d?.stand) daten = d;
      // Beim Start des Browsers sind Seiten oft eher da als der Hintergrund der Erweiterung.
      else if (stumm++ < 20) { gefragt = false; setTimeout(bald, 1000); }
    }
    zeichne(gruppen());
  }
  // Auf großen, unruhigen Seiten seltener: höchstens ein Zwanzigstel der Zeit
  let pause = 300;
  const bald = () => { if (!wartet) wartet = setTimeout(() => { const ab = performance.now(); wartet = 0; pruefe(); pause = Math.min(3000, Math.max(300, 20 * (performance.now() - ab))); }, pause); };

  new MutationObserver(l => { if (l.some(m => !eigene.has(m.target) && ![...m.addedNodes, ...m.removedNodes].some(n => eigene.has(n)))) bald(); })
    .observe(document, { subtree: true, childList: true, attributes: true, attributeFilter: ["class", "style", "hidden", "disabled", "readonly", "type", "open"] });
  let bild = 0;
  const gleich = () => { if (symbole.length && !bild) bild = requestAnimationFrame(() => { bild = 0; lege(); }); };
  for (const n of ["scroll", "resize"]) addEventListener(n, () => { gleich(); if (n === "resize") zu(); }, { capture: true, passive: true });
  setInterval(() => { if (symbole.length && document.visibilityState === "visible") lege(); }, 500);
  // War Cardfold beim Laden der Seite nicht da: noch einmal fragen beim Hineinklicken (auch wenn das Feld schon den Fokus
  // hat) und bei der Rückkehr in den Browser, etwa nach dem Start von Cardfold.
  const nochmal = () => { if (daten.stand === "aus") gefragt = false; bald(); };
  for (const n of ["focusin", "pointerdown"]) addEventListener(n, ev => { if (ev.composedPath()[0]?.localName === "input") nochmal(); }, true);
  addEventListener("focus", ev => { if (ev.target === window && daten.stand === "aus") nochmal(); });
  addEventListener("pageshow", ev => { if (ev.persisted) pruefe(true); });
  document.addEventListener("visibilitychange", () => pruefe(true));

  api.runtime.onMessage.addListener((m, s, zurueck) => {
    if (s.id !== api.runtime.id) return false;
    if (m.was === "melde") { const g = beste(); if (g) sende({ was: "felder", id: m.id, rollen: [...new Set(gruppen().flatMap(rollenVon))], fokus: document.hasFocus() && g.elemente.includes(tief()) }); return false; }
    if (m.was === "auswahl") {
      oeffne(null, [...zeilenFuer(m, m.mitCode, e => { zu(); sende({ was: "gewaehlt", frameId: m.frameId, eintrag: e }); }), [t("abbrechen"), "", zu]], [], t("fuerSeite", m.seite));
      zurueck(true);
      return false;
    }
    if (m.was === "kpxc") { kasten(t("kpxcHinweis"), [[t("verstanden"), () => { leiste?.weg(); leiste = null; }, true]]); return false; }
    if (m.was === "frage") { frageBald(); return false; }
    if (m.was === "hinweis") { kasten(t(m.text), [], m.dauer); return false; }
    if (m.was === "neu") { zu(); pruefe(true); return false; }
    if (m.was === "menue") { const g = beste(r => hat(r, "password", "otp", "user", "member", ...KARTE)); if (g) { const e = tief(); const i = g.rollen.findIndex(Boolean); menue(g.elemente.includes(e) ? e : g.elemente[i]); } return false; }
    if (m.was === "fuelle") { const g = beste(r => passt(m.eintrag, r)); Promise.resolve(g ? einsetzen(g, m.eintrag) : 0).then(zurueck); return true; }
    return false;
  });
  api.storage.local.get({ symbole: true }).then(s => { zeigen = s.symbole; pruefe(); });
  api.storage.onChanged.addListener(a => { if (a.symbole) { zeigen = a.symbole.newValue; pruefe(); } });
  if (top === self) frage();
})();
