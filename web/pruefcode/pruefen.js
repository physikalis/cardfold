"use strict";
const SOLL = __SOLL__;   // von bauen.py aus der Prüfsummenliste eingesetzt, nie online nachgeladen
const TEXTE = {
  de: { titel: "Cardfold Reader prüfen", wozu: "Hier siehst du, ob deine heruntergeladene Datei die echte ist. Prüfe immer auf der Seite, von der du die Datei nicht hast: Datei von GitHub auf physikalis.de prüfen und umgekehrt.",
    soll: "Prüfcode der aktuellen Fassung", pruefen: "Deine Datei", waehlen: "Datei auswählen", ziehen: "oder hierher ziehen. Sie bleibt auf deinem Gerät, nichts wird übertragen.",
    rechnet: "Wird berechnet …", gut: "✔ Echt: Die Datei ist die aktuelle Fassung.", schlecht: "✖ Stimmt nicht überein. Diese Datei nicht benutzen.",
    warum: "Mögliche Gründe: eine ältere Fassung, eine andere Datei, mit „Seite speichern“ statt über den Download geholt oder verändert. Lade sie neu herunter und prüfe noch einmal.",
    fehler: "Die Datei ließ sich nicht lesen oder berechnen.",
    grenzen: "Was der Prüfcode nicht kann", g1: "Sind GitHub und physikalis.de gleichzeitig übernommen, hilft er nicht. Dann schützt nur die GnuPG-Signatur mit einem Schlüssel, den du schon vorher kanntest.",
    g2: "Er gilt für die heruntergeladene Datei. Beim direkten Öffnen im Browser kann ein gehackter Server dir eine andere Datei geben als allen anderen.",
    g3: "Für deinen echten Tresor deshalb: herunterladen, prüfen und genau diese Datei behalten.", g4: "Der Reader selbst zeigt keinen Prüfcode an. Eine Datei, die ihren eigenen Code anzeigt, beweist damit nichts." },
  en: { titel: "Check the Cardfold Reader", wozu: "See whether the file you downloaded is the genuine one. Always check on the site you did not get the file from: check a file from GitHub on physikalis.de and vice versa.",
    soll: "Check code of the current version", pruefen: "Your file", waehlen: "Choose file", ziehen: "or drop it here. It stays on your device, nothing is uploaded.",
    rechnet: "Computing …", gut: "✔ Genuine: this file is the current version.", schlecht: "✖ No match. Do not use this file.",
    warum: "Possible reasons: an older version, a different file, saved with “Save page as” instead of the download, or modified. Download it again and repeat the check.",
    fehler: "The file could not be read or computed.",
    grenzen: "What the check code cannot do", g1: "It does not help if GitHub and physikalis.de are both taken over at the same time. Then only the GnuPG signature protects you, with a key you already knew before.",
    g2: "It applies to the downloaded file. If you open the reader directly in the browser, a hacked server can give you a different file than everyone else.",
    g3: "So for your real vault: download, check and keep exactly this file.", g4: "The reader itself shows no check code. A file showing its own code proves nothing." },
  es: { titel: "Comprobar el Lector de Tarjetero", wozu: "Aquí ves si el archivo que descargaste es el auténtico. Compruébalo siempre en la página de la que no lo descargaste: un archivo de GitHub en physikalis.de y al revés.",
    soll: "Código de comprobación de la versión actual", pruefen: "Tu archivo", waehlen: "Elegir archivo", ziehen: "o suéltalo aquí. Se queda en tu dispositivo, no se envía nada.",
    rechnet: "Calculando …", gut: "✔ Auténtico: el archivo es la versión actual.", schlecht: "✖ No coincide. No uses este archivo.",
    warum: "Posibles motivos: una versión anterior, otro archivo, guardado con «Guardar página» en lugar de la descarga, o modificado. Descárgalo de nuevo y repite la comprobación.",
    fehler: "No se pudo leer o calcular el archivo.",
    grenzen: "Lo que el código no puede hacer", g1: "No ayuda si GitHub y physikalis.de están comprometidos al mismo tiempo. Entonces solo protege la firma GnuPG con una clave que ya conocías antes.",
    g2: "Vale para el archivo descargado. Si abres el lector directamente en el navegador, un servidor atacado puede darte un archivo distinto que a los demás.",
    g3: "Por eso, para tu bóveda real: descarga, comprueba y guarda exactamente ese archivo.", g4: "El propio lector no muestra ningún código. Un archivo que muestra su propio código no demuestra nada." } };
const $ = id => document.getElementById(id);
const neu = (art, text, klasse) => { const e = document.createElement(art); if (text !== undefined) e.textContent = text; if (klasse) e.className = klasse; return e; };
let sprache = ["de", "en", "es"].find(l => (navigator.language || "").toLowerCase().startsWith(l)) || "en";
let ergebnis = null, lauf = 0;   // ergebnis: null | { name, art: "rechnet" | "fehler" | "fertig", summe, code }

function codeZeigen(liste, code) { liste.replaceChildren(...code.map(c => { const li = neu("li"); li.append(neu("span", c.emoji), c[sprache]); return li; })); }
function zeigen() {
  const t = TEXTE[sprache];
  document.documentElement.lang = sprache; document.title = t.titel;
  for (const e of document.querySelectorAll("[data-t]")) e.textContent = t[e.dataset.t];
  for (const b of document.querySelectorAll("nav button")) b.setAttribute("aria-pressed", String(b.dataset.l === sprache));
  codeZeigen($("sollcode"), SOLL.code); $("sollsumme").textContent = SOLL.sha256;
  const feld = $("ergebnis"); feld.replaceChildren();
  if (!ergebnis) return;
  if (ergebnis.art !== "fertig") { feld.append(neu("p", t[ergebnis.art])); return; }
  const gut = ergebnis.summe === SOLL.sha256, urteil = neu("p", gut ? t.gut : t.schlecht, gut ? "gut" : "schlecht"), liste = neu("ul", undefined, "code");
  urteil.id = "urteil"; codeZeigen(liste, ergebnis.code);
  const zeile = neu("p", ergebnis.name + " · SHA-256 ", "leise"); zeile.append(neu("code", ergebnis.summe));
  feld.append(urteil, liste, zeile); if (!gut) feld.append(neu("p", t.warum));
}
async function pruefe(datei) {
  if (!datei) return;
  const nr = ++lauf; ergebnis = { art: "rechnet" }; zeigen();
  let neuErgebnis;
  try { const summe = await CardfoldPruefcode.summe(datei); neuErgebnis = { art: "fertig", name: datei.name, summe, code: await CardfoldPruefcode.ausSumme(summe) }; }
  catch (e) { neuErgebnis = { art: "fehler" }; }
  if (nr !== lauf) return;   // inzwischen wurde eine andere Datei gewählt
  ergebnis = neuErgebnis; zeigen();
}
for (const b of document.querySelectorAll("nav button")) b.addEventListener("click", () => { sprache = b.dataset.l; zeigen(); });
$("datei").addEventListener("change", e => { pruefe(e.target.files[0]); e.target.value = ""; });
// Ganze Seite nimmt Dateien an: Sonst öffnet der Browser eine knapp daneben abgelegte Datei
addEventListener("dragover", e => { e.preventDefault(); $("feld").classList.add("drueber"); });
addEventListener("dragleave", e => { if (!e.relatedTarget) $("feld").classList.remove("drueber"); });
addEventListener("drop", e => { e.preventDefault(); $("feld").classList.remove("drueber"); pruefe(e.dataTransfer.files[0]); });
zeigen();
