// Läuft auf Knopfdruck in der Seite: Felder suchen, zuordnen (felder.js) und füllen bzw. eine neue Anmeldung auslesen.
globalThis.CardfoldSichtbareFelder = () => {
  const TYPEN = ["text", "email", "tel", "number", "password", "url", "month", "search", ""];

  const sichtbar = e => {
    const r = e.getBoundingClientRect(), s = getComputedStyle(e);
    if (r.width < 8 || r.height < 8 || s.visibility !== "visible") return false;
    for (let x = e; x; x = x.parentElement || x.getRootNode().host) if (+getComputedStyle(x).opacity < 0.1) return false;
    return true;
  };
  const suche = wurzel => [...wurzel.querySelectorAll("*")].flatMap(e => [
    ...(e.matches("input, select") ? [e] : []), ...(e.shadowRoot ? suche(e.shadowRoot) : [])]);
  const elemente = suche(document).filter(e => !e.disabled && !e.readOnly && (e.localName === "select" || TYPEN.includes(e.type)) && sichtbar(e));
  const felder = elemente.map(e => ({
    typ: e.localName === "select" ? "select" : e.type, ac: e.getAttribute("autocomplete") || "", name: e.name, id: e.id,
    hinweis: e.getAttribute("placeholder") || "", laenge: e.maxLength || 0, ziffern: e.inputMode === "numeric",
    label: `${e.getAttribute("aria-label") || ""} ${[...(e.labels || [])].map(l => l.textContent).join(" ")}`.trim(),
  }));
  return { elemente, felder };
};

/// Eingetippte Anmeldung { user, pass } oder null; nur aus der Seite selbst, nie aus fremden Rahmen.
globalThis.CardfoldAuslesen = seite => {
  if (location.hostname !== seite || location.protocol !== "https:") return null;
  const { elemente, felder } = globalThis.CardfoldSichtbareFelder();
  return globalThis.CardfoldFelder.anmeldung(felder.map((f, i) => ({ ...f, wert: elemente[i].value || "" })));
};

/// Füllt die Felder und gibt ihre Zahl zurück.
globalThis.CardfoldAusfuellen = (werte, seite) => {
  // Eingebettete Rahmen fremder Anbieter bekommen nichts.
  if (location.hostname !== seite || location.protocol !== "https:") return 0;
  const { zuordnen, wertFuer, auswahl } = globalThis.CardfoldFelder;
  const { elemente, felder } = globalThis.CardfoldSichtbareFelder();

  const setze = (e, wert) => {
    // Über den Setter des Browsers, damit auch React und Verwandte die Änderung bemerken.
    const p = e.localName === "select" ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
    e.focus();
    Object.getOwnPropertyDescriptor(p, "value").set.call(e, wert);
    for (const n of ["input", "change"]) e.dispatchEvent(new Event(n, { bubbles: true, composed: true }));
    e.blur();
    return e.value !== "";
  };
  let n = 0;
  zuordnen(felder).forEach((rolle, i) => {
    if (!rolle) return;
    let wert = wertFuer(rolle, felder[i], werte);
    if (wert && felder[i].typ === "select") wert = auswahl([...elemente[i].options].map(o => ({ wert: o.value, text: o.textContent.trim() })), wert);
    if (wert && setze(elemente[i], wert)) n++;
  });
  return n;
};
