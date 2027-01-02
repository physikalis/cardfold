// ==UserScript==
// @name         Cardfold Codefelder
// @name:en      Cardfold code fields
// @name:es      Cardfold campos de código
// @namespace    https://github.com/physikalis/cardfold
// @version      1.0.0
// @description     Zeigt KeePassXC-Browser auch Codefelder, die es am Namen nicht erkennt (z. B. TAN). Liest keine Werte.
// @description:en  Shows KeePassXC-Browser code fields it does not recognise by name (e.g. TAN). Reads no values.
// @description:es  Muestra a KeePassXC-Browser los campos de código que no reconoce por el nombre (p. ej. TAN). No lee valores.
// @license      GPL-3.0-or-later
// @match        *://*/*
// @run-at       document-end
// @grant        none
// @sandbox      DOM
// ==/UserScript==
(() => {
"use strict";
// Felderkennung für die Safari-Erweiterung. Dieselben Regeln wie in CardfoldAutofillService.kt (Android);
// Änderungen bitte an beiden Stellen. Ohne Zugriff auf die Seite, deshalb mit Node prüfbar (felder.test.mjs).
(() => {
  const hat = (w, ...k) => k.some(x => w.includes(x));

  const KARTE_AC = { "cc-number": "number", "cc-csc": "cvv", "cc-exp": "exp", "cc-exp-month": "month", "cc-exp-year": "year", "cc-name": "holder" };

  // Nummer einer Kunden-, Bonus- oder Mitgliedskarte
  const MITGLIED = ["membernumber", "member_number", "member-number", "member number", "membership", "memberid", "member_id", "member-id", "member id",
    "mitgliedsnummer", "mitgliedsnr", "mitglieds-nr", "kundennummer", "kundennr", "kunden-nr", "kundenkarte", "treuekarte", "bonusnummer", "bonuskarte", "vielflieger",
    "customernumber", "customer_number", "customer-number", "customer number", "loyalty", "frequentflyer", "frequent_flyer", "frequent-flyer", "frequent flyer",
    "número de socio", "numero de socio", "número de cliente", "numero de cliente", "pasajero frecuente"];

  function kartenrolle(ac, w) {
    for (const h of ac) if (KARTE_AC[h]) return KARTE_AC[h];
    if (ac.includes("cc-given-name") || ac.includes("cc-family-name")) return "holder";
    if (hat(w, "cvv", "cvc", "csc", "securitycode", "security_code", "security code", "sicherheitscode", "prüfziffer", "prüfnummer", "kartenprüf")) return "cvv";
    if (hat(w, "cardholder", "card_holder", "card holder", "holdername", "nameoncard", "name on card", "name_on_card", "ccname", "cc_name", "karteninhaber", "name auf der karte")) return "holder";
    if (hat(w, "expmonth", "exp_month", "exp-month", "expirymonth", "expiry_month", "expirationmonth", "ccmonth", "cc_month", "ablaufmonat")) return "month";
    if (hat(w, "expyear", "exp_year", "exp-year", "expiryyear", "expiry_year", "expirationyear", "ccyear", "cc_year", "ablaufjahr")) return "year";
    if (hat(w, "expir", "expdate", "exp_date", "exp-date", "ablauf", "gültig bis", "gueltig", "valid thru", "mm/yy", "mm/jj", "mm / yy", "mm / jj")) return "exp";
    if (hat(w, ...MITGLIED)) return "member";
    if (hat(w, "cardnumber", "card_number", "card-number", "card number", "ccnumber", "cc_number", "ccnum", "kartennummer", "creditcard", "kreditkarte")) return "number";
    return null;
  }

  /// Zwei Felder nebeneinander, die nur „MM“ und „JJ“ heißen
  const nurMonat = f => [f.hinweis, f.label].some(x => /^\s*mm\s*$/i.test(x || ""));
  const nurJahr = f => [f.hinweis, f.label].some(x => /^\s*(jj|yy|aa){1,2}\s*$/i.test(x || ""));
  /// Wiederholung eines neuen Passworts, auch ohne Kennzeichnung (Apple: confirmPassword)
  const WIEDERHOLT = /confirm|repeat|retype|re-?enter|wiederhol|best(ä|ae)tig|repet|repit/;
  /// Kennung im Namen des Feldes: „username“, „login[email]“, „j_username“
  const KENNUNG = /(^|[\[._-])(user(_?name|_?id)?|login(_?name|_?id)?|e-?mail|benutzer(name|kennung)?|usuario)\]?$/;

  // Codefelder. Die vier Muster stehen wortgleich in CardfoldAutofillService.kt (felder.test.mjs vergleicht sie).
  const CODE_STARK = /totp|2fa|2fpin|2sv|two[-_ ]?f(a|act|ak)|two[-_ ]?step|zwei[-_ ]?faktor|doble[-_ ]?factor|dos[-_ ]?factores|authenticator|one[-_ ]?time[-_ ]?(code|pass|pin|pw|token)|ein(mal|weg)[-_ ]?(code|kode|kennwort|passwort|pin)|(^|[^a-zäöüß])(otp|tan|mfa|otc)([^a-zäöüß]|$)|(^|[^a-zäöüß]|sms|txt|user|input|mail|login)(otp|mfa)[-_ ]?(code|input|pin|pass|field|feld|value|token|digit)|(^|[^a-zäöüß])(sms|m|push|photo|foto|chip|i|e|mail|app|qr)[-_ ]?tan([^a-zäöüß]|$)|(^|[^a-zäöüß]|sms|push|photo|foto|txt)tan[-_ ]?(code|nummer|nr|eingabe|eingeben|feld|input|field|wert|value)|(auth|authentication|authentifizierungs?|autorisierungs|authorization|verify|verification|verifizierungs|verif|bestätigungs|bestaetigungs|login|anmelde|sms|email|e-mail|access|zugangs|freigabe)[-_ ]?(code|kode|token)|c[oó]digo de (verificaci[oó]n|autenticaci[oó]n|acceso|un solo uso|uso [uú]nico)|code de (v[eé]rification|validation)|clave (din[aá]mica|temporal)/;
  const CODE_SCHWACH = /(^|[^a-zäöüß])(code|kode|c[oó]digo|token|challenge|verification|verificaci[oó]n|passcode|digits?|factor)([^a-zäöüß]|$)/;
  const CODE_PRUEF = /security[-_ ]?code|sicherheitscode|c[oó]digo de seguridad/;
  const CODE_NICHT = /post|plz|zip|promo|coupon|cup[oó]n|gutschein|voucher|rabatt|discount|descuento|(^|[^a-zäöüß])aktions|campaign|country|l[äa]nder|pa[ií]s|area|dial|vorwahl|captcha|refer|invit|einlad|empfehl|gift|geschenk|regalo|bar[-_ ]?code|qr[-_ ]?code|sort[-_ ]?code|swift|bic|iban|bank|produ|artikel|article|item|sku|color|colour|farb|source|lang|class|klasse|kurs|course|join|game|spiel|tax|steuer|station|airport|flug|flight|tracking|sendung|paket|reserv|buchung|booking|confirmation number|store|filial|branch|agent|partner|member|mitglied|kunden|customer|search|such|cvv|cvc|csc/;

  /// 2 = sicher ein Einmalcode, 1 = nur mit Zahlenfeld oder als einziges Feld der Seite, 0 = nein
  const codeArt = (ac, w) => ac.includes("one-time-code") ? 2 : w.includes("captcha") ? 0 : CODE_STARK.test(w) ? 2
    : (CODE_SCHWACH.test(w) || CODE_PRUEF.test(w)) && !CODE_NICHT.test(w) ? 1 : 0;
  /// „txtTanInput“ → „txt tan input“, damit Wortgrenzen auch in Kennungen gelten
  const worte = t => (t || "").replace(/([a-zäöü])([A-Z])/g, "$1 $2").toLowerCase();
  const TEXT = ["text", "tel", "number", "password", ""];

  /// Felder in Seitenreihenfolge: { typ, ac, name, id, hinweis, label } → Rolle je Feld (oder null).
  /// Unsichtbare und gesperrte Felder gibt der Aufrufer gar nicht erst herein.
  function zuordnen(felder) {
    const rollen = felder.map(() => null), da = new Set();
    // Ein Kästchen je Ziffer: vier bis acht Felder der Länge 1 hintereinander
    const einer = f => f.laenge === 1 && TEXT.includes(f.typ);
    for (let i = 0; i < felder.length; i++) {
      let n = 0;
      while (i + n < felder.length && einer(felder[i + n])) n++;
      if (n >= 4 && n <= 8 && !da.has("otp")) { for (let k = 0; k < n; k++) { rollen[i + k] = "otp"; felder[i + k].stelle = k; felder[i + k].stellen = n; } da.add("otp"); }
      i += n;
    }
    // Kartennummer in Gruppen: 4-4-4-4, 4-6-5 (American Express) oder 4-4-4-4-3
    for (let i = 0; i < felder.length; i++) {
      const art = f => kartenrolle((f.ac || "").toLowerCase().split(/\s+/), [f.id, f.hinweis, f.name, f.label].map(x => (x || "").toLowerCase()).join(" "));
      if (rollen[i] || art(felder[i]) !== "number") continue;
      let n = 0, summe = 0;
      const teil = f => f && TEXT.includes(f.typ) && f.laenge >= 3 && f.laenge <= 6 && [null, "number"].includes(art(f));
      while (summe < 15 && teil(felder[i + n])) summe += felder[i + n++].laenge;
      if (summe === 16 && felder[i + n]?.laenge === 3 && teil(felder[i + n]) && art(felder[i + n]) === "number") summe += felder[i + n++].laenge;
      if (n < 3 || ![15, 16, 19].includes(summe)) break;
      for (let k = 0, ab = 0; k < n; ab += felder[i + k++].laenge) { rollen[i + k] = "number"; Object.assign(felder[i + k], { stelle: k, stellen: n, ab, summe }); }
      da.add("number");
      break;
    }
    const allein = felder.filter(f => f.typ !== "search" && f.typ !== "select").length === 1;
    const neu = f => /(^|\s)new-password(\s|$)/i.test(f?.ac || "");
    let letztes = -1;
    const setze = (i, r) => { rollen[i] = r; da.add(r); };
    felder.forEach((f, i) => {
      if (rollen[i]) return;
      const ac = (f.ac || "").toLowerCase().split(/\s+/).filter(Boolean);
      const w = [f.id, f.hinweis, f.name, f.label].map(x => (x || "").toLowerCase()).join(" ");
      const wc = [f.id, f.hinweis, f.name, f.label].map(worte).join(" "), code = codeArt(ac, wc);
      // „Sicherheitscode“ ist nur neben anderen Kartenfeldern die Prüfnummer der Karte.
      let karte = kartenrolle(ac, w);
      if (karte === "cvv" && !ac.includes("cc-csc") && code && !["number", "exp", "month", "year", "holder"].some(r => da.has(r)) && (f.laenge < 1 || f.laenge > 4 || !f.laenge)) karte = null;
      if (karte === "member") {
        // Steht dahinter ein Passwortfeld, ist die Kundennummer die Anmeldekennung (siehe unten).
        if (["email", "password", "select"].includes(f.typ) || ac.includes("username") || ac.includes("email")) karte = null;
        else { if (!da.has("password")) letztes = i; if (!da.has("member")) setze(i, "member"); return; }
      }
      if (!karte && nurMonat(f) && felder[i + 1] && nurJahr(felder[i + 1])) karte = "month";
      if (!karte && nurJahr(f) && i > 0 && nurMonat(felder[i - 1])) karte = "year";
      if (karte) { if (!da.has(karte)) setze(i, karte); return; }
      if (f.typ === "select") return;
      // Neues Passwort: dort gehört nie das alte hinein.
      if (ac.includes("new-password")) return;
      if (f.typ === "password" && !ac.includes("current-password") && !code && (neu(felder[i - 1]) || (WIEDERHOLT.test(w) && felder.slice(0, i).some(neu)))) return;
      const istCode = code === 2 || (code === 1 && (["tel", "number"].includes(f.typ) || f.ziffern || (f.laenge >= 4 && f.laenge <= 10) || allein));
      if (istCode && !ac.includes("current-password") && (f.typ !== "password" || code === 2)) { if (!da.has("otp")) setze(i, "otp"); return; }
      if (f.typ === "password" || ac.includes("current-password")) {
        if (da.has("password")) return;
        setze(i, "password");
        if (!da.has("user") && letztes >= 0) {
          if (rollen[letztes] === "member") da.delete("member");
          setze(letztes, "user");
        }
        return;
      }
      if (f.typ === "search") return;
      const kennung = `${(f.id || "").toLowerCase()} ${(f.hinweis || "").toLowerCase()}`;
      if (ac.includes("username") || KENNUNG.test((f.name || "").toLowerCase()) || ac.includes("email") || f.typ === "email" || hat(kennung, "user", "mail", "login", "benutzer")) { if (!da.has("user")) setze(i, "user"); return; }
      if (!da.has("password")) letztes = i;
    });
    return rollen;
  }

  /// „08/2029“, „08/29“, „2029-08“ oder „31.08.2029“ → [Monat, Jahr]; null, wenn unlesbar.
  function ablauf(t) {
    let m = /^\s*(\d{4})-(\d{1,2})(?:-\d{1,2})?\s*$/.exec(t);
    let mo, ja;
    if (m) [ja, mo] = [m[1], m[2]];
    else if ((m = /^\s*(?:\d{1,2}\.)?(\d{1,2})\s*[/.-]\s*(\d{4}|\d{2})\s*$/.exec(t))) [mo, ja] = [m[1], m[2]];
    else return null;
    if (+mo < 1 || +mo > 12) return null;
    return [mo.padStart(2, "0"), ja.length === 2 ? "20" + ja : ja];
  }

  /// Wert in der Schreibweise, die das Feld erwartet; null = nicht ausfüllen.
  function wertFuer(rolle, f, werte) {
    const laenge = f.laenge > 0 ? f.laenge : 0;
    if (rolle === "exp" || rolle === "month" || rolle === "year") {
      const a = ablauf(werte.exp || "");
      if (!a) return null;
      const [mo, ja] = a, w = `${f.hinweis || ""} ${f.label || ""}`.toLowerCase();
      if (rolle === "month") return mo;
      if (rolle === "year") return laenge === 2 || (/(^|[^yj])(yy|jj)([^yj]|$)/.test(w) && laenge !== 4) ? ja.slice(2) : ja;
      if (f.typ === "month") return `${ja}-${mo}`;
      if (laenge === 4) return mo + ja.slice(2);
      return /yyyy|jjjj/.test(w) || laenge === 7 ? `${mo}/${ja}` : `${mo}/${ja.slice(2)}`;
    }
    // Vielflieger- und Kundenkonten: Die Nummer der Karte ist dort oft der Benutzername.
    const v = werte[rolle] || (rolle === "user" ? werte.member : null);
    if (!v) return null;
    if (rolle === "member") { const n = v.replace(/\s/g, ""); return laenge && n.length > laenge ? null : n; }
    if (rolle === "number" || rolle === "cvv" || rolle === "otp") {
      const ziffern = v.replace(/\D/g, "");
      if (rolle === "otp" && f.stellen) return ziffern.length === f.stellen ? ziffern[f.stelle] : null;
      if (rolle === "number" && f.stellen) return ziffern.length <= f.summe ? ziffern.slice(f.ab, f.ab + laenge) || null : null;
      return laenge && ziffern.length > laenge ? null : ziffern;
    }
    return v;
  }

  /// Passende Auswahl (Monat oder Jahr) in einer Aufklappliste: [{ wert, text }] → Wert oder null.
  function auswahl(optionen, ziel) {
    const zahl = +ziel, passt = s => /^\s*\d+/.test(s) && [zahl, zahl % 100].includes(parseInt(s, 10));
    // Der sichtbare Text zählt; der interne Wert nur, wenn kein Text eine Zahl nennt (manche Seiten zählen Monate ab 0).
    const o = optionen.find(o => passt(o.text)) || (optionen.some(o => /^\s*\d+/.test(o.text)) ? null : optionen.find(o => passt(o.wert)));
    return o ? o.wert : null;
  }

  /// Eingetippte Anmeldung zum Speichern: Felder wie bei `zuordnen`, dazu `wert` → { user, pass } oder null.
  function anmeldung(felder) {
    const ac = f => (f.ac || "").toLowerCase().split(/\s+/);
    const pw = felder.map((f, i) => i).filter(i => (felder[i].typ === "password" || ac(felder[i]).some(a => a === "current-password" || a === "new-password")) && felder[i].wert
      && !ac(felder[i]).some(a => a.startsWith("cc-")) && !["cvv", "exp"].includes(zuordnen([felder[i]])[0]));
    if (!pw.length) return null;
    // Neues Passwort zuerst; ohne Kennzeichnung gelten zwei gleiche Eingaben als neues Passwort mit Wiederholung.
    const neu = pw.find(i => ac(felder[i]).includes("new-password")) ?? pw.find((i, k) => pw.slice(k + 1).some(j => felder[j].wert === felder[i].wert)) ?? pw[0];
    const rollen = zuordnen(felder);
    let u = rollen.indexOf("user");
    if (u < 0 || !felder[u].wert) {
      const davor = felder.map((f, i) => i).filter(i => i < pw[0] && ["text", "email", "tel", ""].includes(felder[i].typ) && felder[i].wert && ["member", null].includes(rollen[i]));
      u = davor.length ? davor[davor.length - 1] : -1;
    }
    return { user: u < 0 ? "" : felder[u].wert.trim(), pass: felder[neu].wert };
  }

  globalThis.CardfoldFelder = { zuordnen, wertFuer, auswahl, ablauf, anmeldung };
})();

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

})();
