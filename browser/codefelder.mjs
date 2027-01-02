// Kennzeichnet Felder für Zwei-Faktor-Codes, die KeePassXC-Browser am Namen nicht erkennt (z. B. „TAN“), als
// autocomplete="one-time-code". Die Erweiterung zeigt dort dann ihr Uhr-Symbol und füllt den Code aus Cardfold ein.
// Liest und schreibt keine Werte. Die Regeln kommen aus ios/safari/seite/felder.js (bauen.mjs setzt beides zusammen).
(() => {
  const TYPEN = ["text", "tel", "number", ""];
  const feld = e => ({
    typ: e.type, ac: e.getAttribute("autocomplete") || "", name: e.name, id: e.id, hinweis: e.placeholder, laenge: e.maxLength > 0 ? e.maxLength : 0,
    ziffern: e.inputMode === "numeric", label: `${e.getAttribute("aria-label") || ""} ${[...(e.labels || [])].map(l => l.textContent).join(" ")}`.trim(),
  });
  const kennzeichnen = () => {
    const alle = [...document.querySelectorAll("input")].filter(e => !["hidden", "submit", "button", "image", "reset", "checkbox", "radio", "file", "range", "color"].includes(e.type) && !e.disabled && e.getClientRects().length);
    if (!alle.length) return;
    const felder = alle.map(feld);
    globalThis.CardfoldFelder.zuordnen(felder).forEach((rolle, i) => {
      // Kästchen je Ziffer und bereits gekennzeichnete Felder erkennt die Erweiterung selbst.
      if (rolle === "otp" && !felder[i].stellen && TYPEN.includes(felder[i].typ) && !felder[i].ac.toLowerCase().includes("one-time-code")) alle[i].setAttribute("autocomplete", "one-time-code");
    });
  };
  kennzeichnen();
  // Seiten, die das Codefeld erst nach der Anmeldung einblenden
  let wartet = false;
  new MutationObserver(l => {
    if (!l.some(m => m.type === "attributes" || [...m.addedNodes].some(n => n.nodeType === 1))) return;
    // Sofort, damit die Kennzeichnung vor der Erweiterung da ist; danach höchstens alle 200 ms.
    if (wartet) return;
    wartet = true;
    kennzeichnen();
    setTimeout(() => { wartet = false; kennzeichnen(); }, 200);
  }).observe(document.documentElement, { childList: true, subtree: true, attributes: true, attributeFilter: ["style", "class", "hidden"] });
})();
