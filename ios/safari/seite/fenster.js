// Fenster der Erweiterung: zeigt den in Cardfold freigegebenen Eintrag und füllt die offene Seite auf Knopfdruck aus.
const t = (k, ...a) => browser.i18n.getMessage(k, a);
const $ = id => document.getElementById(id);
const app = nachricht => browser.runtime.sendNativeMessage("de.physikalis.cardfold", nachricht);
const melde = text => { $("hinweis").textContent = text; };

async function start() {
  const [tab] = await browser.tabs.query({ active: true, currentWindow: true });
  let seite = "";
  // Passwörter nur über eine verschlüsselte Verbindung.
  try { const u = new URL(tab.url); if (u.protocol === "https:") seite = u.hostname; } catch { /* keine Webseite */ }
  if (!seite) return melde(t("nurHttps"));
  const s = await app({ was: "stand", seite });
  if (!s?.titel) return melde(t("leer"));
  $("titel").textContent = s.titel;
  melde(s.passwort && !s.passt ? t("fremd", s.adresse || "–", seite) : t("bereit", seite));
  const k = $("ausfuellen");
  k.textContent = t("ausfuellen");
  k.hidden = false;
  k.onclick = async () => {
    k.disabled = true;
    try {
      const { werte } = await app({ was: "werte", seite });
      const ziel = { tabId: tab.id, allFrames: true };
      await browser.scripting.executeScript({ target: ziel, files: ["felder.js", "ausfuellen.js"] });
      const r = await browser.scripting.executeScript({ target: ziel, func: (w, s) => globalThis.CardfoldAusfuellen(w, s), args: [werte || {}, seite] });
      const n = r.reduce((a, x) => a + (x?.result || 0), 0);
      melde(n ? t("fertig", String(n)) : t("nichts"));
      k.hidden = n > 0;
    } catch { melde(t("fehler")); }
    k.disabled = false;
  };
}
start().catch(() => melde(t("fehler")));
