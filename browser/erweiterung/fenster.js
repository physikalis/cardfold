// Menü des Symbolleistenknopfs: Einträge zur offenen Seite, Adresse hinzufügen, sperren, Schalter.
const api = globalThis.browser ?? globalThis.chrome;
const t = (k, ...a) => api.i18n.getMessage(k, a);
const $ = id => document.getElementById(id);
const melde = text => { $("hinweis").textContent = text; };
let tab, frame;
const sende = m => api.runtime.sendMessage({ ...m, tab });

function knopf(e, beiKlick) {
  const k = document.createElement("button"), b = document.createElement("b"), s = document.createElement("span");
  k.className = "eintrag";
  b.textContent = e.name || t("ohneTitel");
  s.textContent = [e.zusatz, e.adresse].filter(Boolean).join(" · ");
  k.append(b, ...(s.textContent ? [s] : []));
  k.onclick = async () => { k.disabled = true; try { await beiKlick(); } finally { k.disabled = e.geht === false; } };
  k.disabled = e.geht === false;
  return k;
}

function haupt(text, was) {
  const k = $("tun");
  k.textContent = t(text); k.hidden = false; k.disabled = false;
  k.onclick = async () => { k.disabled = true; await sende({ was }); zeige(); };
}

/// Einsetzen; passt die Adresse nicht oder ist die Seite unverschlüsselt, fragt Cardfold nach. Eine fremde Adresse lässt
/// sich danach gleich ergänzen.
async function fuelle(e, sonst, s) {
  $("tun").hidden = true;
  if (e.art === "anmeldung" && (!e.stufe || s.unsicher)) melde(t("adresseWarte"));
  const r = await sende({ was: "fuellen", eintrag: e, frame });
  melde(r?.n > 0 ? t("gefuellt", String(r.n)) : sonst);
  if (r?.n > 0 && r.passt && frame !== undefined) setTimeout(() => close(), 900);
  if (r?.n > 0 && !r.passt) ergaenze(e, r.url);
}

function ergaenze(e, url) {
  const k = $("tun");
  k.textContent = t("adresseErgaenzen", e.name || t("ohneTitel")); k.hidden = false; k.disabled = false;
  k.onclick = async () => {
    k.disabled = true; melde(t("adresseWarte"));
    const ok = await sende({ was: "adresse", uuid: e.uuid, url });
    if (ok !== true) { k.disabled = false; return melde(t("nichtGeklappt")); }
    $("suche").value = ""; $("treffer").replaceChildren();
    await zeige();
    melde(t("adresseFertig"));
  };
}

async function zeige() {
  $("tun").hidden = true; $("liste").replaceChildren(); $("adresse").hidden = true; melde("");
  const s = await sende({ was: "stand" });
  $("sperren").hidden = s?.stand !== "bereit";
  if (!s?.stand || s.stand === "aus") return melde(t("aus"));
  if (s.stand === "zu") { melde(t("zu")); return haupt("entsperren", "entsperren"); }
  if (s.stand === "fremd") { melde(t("fremd")); return haupt("verbinden", "verknuepfen"); }
  if (!s.felder) melde(t("nichtsHier"));
  const teil = (titel, l) => {
    if (!l.length) return;
    const h = document.createElement("h2");
    h.textContent = titel;
    $("liste").append(h, ...l.map(e => knopf(e, async () => {
      await fuelle(e, t("imFeld"), s);
    })));
  };
  const konten = s.eintraege.filter(e => e.art === "anmeldung");
  teil(t("fuerSeite", s.seite), konten);
  if (s.seite && !konten.length && s.felder) melde(t("keinEintrag", s.seite));
  teil(t("karten"), s.eintraege.filter(e => e.art !== "anmeldung" && e.geht));
  $("zwei").hidden = !s.kpxc;
  $("adresse").hidden = !s.seite;
  if (frame !== undefined) $("suche").focus();
  $("suche").oninput = async () => {
    const text = $("suche").value, l = text.trim() ? await sende({ was: "suche", text, url: s.url }) : [];
    if (text !== $("suche").value) return;
    if (l?.fehler) melde(t(l.getrennt ? "getrennt" : l.fehler === 5 ? "aus" : "zu"));
    $("treffer").replaceChildren(...(Array.isArray(l) ? l : []).map(e => knopf(e, async () => {
      if (s.felder) return fuelle(e, t("nichtGeklappt"), s);
      melde(""); ergaenze(e, s.url);
    })));
  };
}

async function start() {
  document.documentElement.lang = api.i18n.getUILanguage();
  // Als eigenes Fenster aus dem Menü im Feld: mit Tab und Rahmen
  const p = new URLSearchParams(location.search);
  if (p.has("frame")) frame = +p.get("frame");
  tab = +p.get("tab") || (await api.tabs.query({ active: true, currentWindow: true }))[0]?.id;
  $("kopf").textContent = t("name").split(" – ")[0];
  $("sperren").textContent = t("sperren");
  $("sperren").onclick = async () => { await sende({ was: "sperren" }); zeige(); };
  $("adresseText").textContent = t("andererEintrag");
  $("zwei").textContent = t("kpxcHinweis");
  $("suche").placeholder = t("suchen");
  const stand = await api.storage.local.get({ symbole: true, speichern: true });
  for (const [k, text] of [["symbole", "symboleZeigen"], ["speichern", "speichernAnbieten"]]) {
    $(k).checked = stand[k];
    $(k).parentElement.querySelector("span").textContent = t(text);
    $(k).onchange = () => api.storage.local.set({ [k]: $(k).checked });
  }
  await zeige();
}
start();
