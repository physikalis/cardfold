// Fenster der Erweiterung: füllt die offene Seite mit dem in Cardfold freigegebenen Eintrag aus und merkt eine dort
// eingetippte Anmeldung für Cardfold vor. Beides geschieht nur auf Knopfdruck.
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
  const ziel = { tabId: tab.id, allFrames: true };
  const inSeite = async (func, ...args) => {
    await browser.scripting.executeScript({ target: ziel, files: ["felder.js", "ausfuellen.js"] });
    return (await browser.scripting.executeScript({ target: ziel, func, args })).map(x => x?.result);
  };
  const knopf = (id, tun, ...a) => {
    const k = $(id);
    k.textContent = t(id, ...a);
    k.hidden = false;
    k.onclick = async () => {
      k.disabled = true;
      try { k.hidden = await tun(); } catch { melde(t("fehler")); }
      k.disabled = false;
    };
  };

  const s = await app({ was: "stand", seite });
  if (s?.titel) {
    $("titel").textContent = s.titel;
    melde((s.passwort || s.ergaenzbar) && !s.passt ? t("fremd", s.adresse || "–", seite) : t("bereit", seite));
    knopf("ausfuellen", async () => {
      const { werte } = await app({ was: "werte", seite });
      const n = (await inSeite((w, s) => globalThis.CardfoldAusfuellen(w, s), werte || {}, seite)).reduce((a, x) => a + (x || 0), 0);
      melde(n ? t("fertig", String(n)) : t("nichts"));
      return n > 0;
    });
    // Wie die Erweiterung am PC: Adresse zum Eintrag vormerken; hinzugefügt wird sie nach Rückfrage in Cardfold.
    if (s.ergaenzbar) knopf("adresseErgaenzen", async () => {
      const { ok } = await app({ was: "adresse", seite });
      melde(t(ok ? "adresseVorgemerkt" : "nichtVorgemerkt"));
      return ok;
    }, s.titel);
  } else melde(t("leer"));
  if (s?.speichern) knopf("speichern", async () => {
    const a = (await inSeite(s => globalThis.CardfoldAuslesen(s), seite)).find(x => x?.pass);
    if (!a) { melde(t("ohnePasswort")); return false; }
    const { ok } = await app({ was: "speichern", seite, user: a.user, pass: a.pass });
    melde(t(ok ? "vorgemerkt" : "nichtVorgemerkt"));
    return ok;
  });
}
start().catch(() => melde(t("fehler")));
