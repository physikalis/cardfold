// Felderkennung für die Safari-Erweiterung. Dieselben Regeln wie in CardfoldAutofillService.kt (Android);
// Änderungen bitte an beiden Stellen. Ohne Zugriff auf die Seite, deshalb mit Node prüfbar (felder.test.mjs).
(() => {
  const hat = (w, ...k) => k.some(x => w.includes(x));

  const KARTE_AC = { "cc-number": "number", "cc-csc": "cvv", "cc-exp": "exp", "cc-exp-month": "month", "cc-exp-year": "year", "cc-name": "holder" };

  function kartenrolle(ac, w) {
    for (const h of ac) if (KARTE_AC[h]) return KARTE_AC[h];
    if (ac.includes("cc-given-name") || ac.includes("cc-family-name")) return "holder";
    if (hat(w, "cvv", "cvc", "csc", "securitycode", "security_code", "security code", "sicherheitscode", "prüfziffer", "prüfnummer", "kartenprüf")) return "cvv";
    if (hat(w, "cardholder", "card_holder", "card holder", "holdername", "nameoncard", "name on card", "name_on_card", "ccname", "cc_name", "karteninhaber", "name auf der karte")) return "holder";
    if (hat(w, "expmonth", "exp_month", "exp-month", "expirymonth", "expiry_month", "expirationmonth", "ccmonth", "cc_month", "ablaufmonat")) return "month";
    if (hat(w, "expyear", "exp_year", "exp-year", "expiryyear", "expiry_year", "expirationyear", "ccyear", "cc_year", "ablaufjahr")) return "year";
    if (hat(w, "expir", "expdate", "exp_date", "exp-date", "ablauf", "gültig bis", "gueltig", "valid thru", "mm/yy", "mm/jj", "mm / yy", "mm / jj")) return "exp";
    if (hat(w, "cardnumber", "card_number", "card-number", "card number", "ccnumber", "cc_number", "ccnum", "kartennummer", "creditcard", "kreditkarte")) return "number";
    return null;
  }

  const istOtp = (ac, w) => ac.includes("one-time-code")
    || hat(w, "totp", "one-time", "onetime", "one_time", "otp_code", "otpcode", "otp-code", "2fa", "twofactor", "two-factor", "two_factor", "mfa_code", "mfacode",
      "authenticator", "verification code", "verificationcode", "einmalcode", "einmal-code", "zwei-faktor", "authentifizierungscode", "bestätigungscode")
    || /(^|[^a-z])otp([^a-z]|$)/.test(w);

  /// Felder in Seitenreihenfolge: { typ, ac, name, id, hinweis, label } → Rolle je Feld (oder null).
  /// Unsichtbare und gesperrte Felder gibt der Aufrufer gar nicht erst herein.
  function zuordnen(felder) {
    const rollen = felder.map(() => null), da = new Set();
    let letztes = -1;
    const setze = (i, r) => { rollen[i] = r; da.add(r); };
    felder.forEach((f, i) => {
      const ac = (f.ac || "").toLowerCase().split(/\s+/).filter(Boolean);
      const w = [f.id, f.hinweis, f.name, f.label].map(x => (x || "").toLowerCase()).join(" ");
      const karte = kartenrolle(ac, w);
      if (karte) { if (!da.has(karte)) setze(i, karte); return; }
      if (f.typ === "select") return;
      // Neues Passwort: dort gehört nie das alte hinein.
      if (ac.includes("new-password")) return;
      if (f.typ === "password" || ac.includes("current-password")) {
        if (da.has("password")) return;
        setze(i, "password");
        if (!da.has("user") && letztes >= 0) setze(letztes, "user");
        return;
      }
      if (istOtp(ac, w)) { if (!da.has("otp")) setze(i, "otp"); return; }
      if (f.typ === "search") return;
      const kennung = `${(f.id || "").toLowerCase()} ${(f.hinweis || "").toLowerCase()}`;
      if (ac.includes("username") || ac.includes("email") || f.typ === "email" || hat(kennung, "user", "mail", "login", "benutzer")) { if (!da.has("user")) setze(i, "user"); return; }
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
    const v = werte[rolle];
    if (!v) return null;
    if (rolle === "number" || rolle === "cvv" || rolle === "otp") {
      const ziffern = v.replace(/\D/g, "");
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

  globalThis.CardfoldFelder = { zuordnen, wertFuer, auswahl, ablauf };
})();
