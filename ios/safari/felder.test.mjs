// node --test ios/safari/
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import "./seite/felder.js";
const { zuordnen, wertFuer, auswahl, ablauf, anmeldung } = globalThis.CardfoldFelder;
const f = (typ, o = {}) => ({ typ, ...o });

test("Anmeldung mit und ohne Hinweise", () => {
  assert.deepEqual(zuordnen([f("email", { ac: "username" }), f("password", { ac: "current-password" })]), ["user", "password"]);
  assert.deepEqual(zuordnen([f("search", { name: "q" }), f("text", { name: "kundennummer" }), f("password")]), [null, "user", "password"]);
  assert.deepEqual(zuordnen([f("text", { id: "login_name" })]), ["user"]);
  assert.deepEqual(zuordnen([f("text", { name: "vorname" })]), [null]);
});
test("neues Passwort bleibt leer", () => {
  assert.deepEqual(zuordnen([f("password", { ac: "current-password" }), f("password", { ac: "new-password" }), f("password", { ac: "new-password" })]), ["password", null, null]);
});
test("Wiederholung des neuen Passworts ohne Kennzeichnung (Apple-Konto)", () => {
  const apple = [f("text", { name: "firstName" }), f("text", { name: "lastName" }), f("select"), f("email", { name: "appleId" }), f("password", { name: "password", ac: "new-password" }), f("password", { name: "confirmPassword" }), f("tel", { name: "phoneNumber" }), f("text", { name: "captcha" })];
  assert.deepEqual(zuordnen(apple), [null, null, null, "user", null, null, null, null]);
  assert.deepEqual(zuordnen([f("password", { ac: "new-password" }), f("text", { name: "hinweis" }), f("password", { label: "Passwort bestätigen" })]), [null, null, null]);
  // Registrierung und Anmeldung auf einer Seite: Das Anmeldefeld bleibt ein Passwortfeld.
  assert.deepEqual(zuordnen([f("email"), f("password", { ac: "new-password" }), f("text", { name: "username" }), f("password", { name: "pw" })]).slice(3), ["password"]);
  assert.deepEqual(zuordnen([f("password", { ac: "new-password" }), f("password", { ac: "current-password" })]), [null, "password"]);
});
test("Kennung im Namen des Feldes", () => {
  for (const name of ["username", "user", "login", "login[email]", "j_username", "user_login", "loginName", "Benutzername"]) assert.deepEqual(zuordnen([f("text", { name })]), ["user"], name);
  for (const name of ["vorname", "nickname", "mailing", "userAgent", "username_hint"]) assert.deepEqual(zuordnen([f("text", { name })]), [null], name);
});
test("Zwei-Faktor-Code", () => {
  assert.deepEqual(zuordnen([f("text", { ac: "one-time-code" })]), ["otp"]);
  assert.deepEqual(zuordnen([f("tel", { name: "otp" })]), ["otp"]);
  assert.deepEqual(zuordnen([f("text", { name: "hotpot" })]), [null]);
});
const rolle = (typ, o, ...rest) => zuordnen([f(typ, o), ...rest])[0];
test("Codefelder mit vielen Namen", () => {
  // Zwei Felder auf der Seite, damit die Regel „einziges Feld“ nicht greift
  const noch = () => f("text", { name: "bemerkung" });
  for (const o of [{ name: "tan", hinweis: "TAN" }, { id: "txtTan" }, { id: "tanInput" }, { label: "TAN eingeben" }, { name: "pushTan" }, { name: "sms-tan" }, { label: "mTAN" }, { name: "otp" }, { id: "userOtp" },
    { name: "otpCode" }, { name: "totp" }, { name: "2fa_code" }, { name: "twoFactorCode" }, { name: "twofactor_token" }, { name: "two_factor_auth" }, { name: "mfa" }, { id: "mfaCode" }, { label: "Zwei-Faktor-Code" },
    { label: "Einmalpasswort" }, { label: "Einmal-Code" }, { name: "one_time_password" }, { name: "onetimecode" }, { label: "Authenticator app" }, { name: "authCode" }, { name: "verificationCode" }, { label: "Verification code" },
    { label: "Bestätigungscode" }, { label: "Authentifizierungscode" }, { label: "Código de verificación" }, { label: "Clave dinámica" }, { label: "Code de vérification" }, { name: "loginCode" }, { name: "smsCode" }, { ac: "one-time-code" }])
    assert.equal(rolle("text", o, noch()), "otp", JSON.stringify(o));
});
test("bloßes „Code“ nur als Zahlenfeld, mit Codelänge oder allein auf der Seite", () => {
  const noch = f("text", { name: "bemerkung" });
  for (const o of [{ name: "code" }, { label: "Token" }, { name: "challenge" }]) {
    assert.equal(rolle("text", o), "otp", JSON.stringify(o));
    assert.equal(rolle("text", o, noch), null, JSON.stringify(o));
    assert.equal(rolle("tel", o, noch), "otp", JSON.stringify(o));
    assert.equal(rolle("text", { ...o, laenge: 6 }, noch), "otp", JSON.stringify(o));
    assert.equal(rolle("text", { ...o, ziffern: true }, noch), "otp", JSON.stringify(o));
  }
});
test("keine Codefelder", () => {
  for (const o of [{ name: "postalCode" }, { label: "Postleitzahl Code" }, { name: "zipCode" }, { label: "Gutscheincode" }, { name: "promo_code" }, { name: "countryCode" }, { label: "Vorwahl" }, { name: "captcha_code" }, { label: "Aktionscode" },
    { name: "capitan" }, { label: "Titan" }, { name: "standort" }, { name: "hotpink" }, { name: "hotpot" }, { name: "distanz" }, { label: "One-time payment" }, { label: "Einmalkauf" }, { name: "swiftCode" }, { label: "QR-Code" }, { name: "productCode" },
    { name: "kontonummer" }, { label: "Tanzkurs" }, { name: "instant" }, { label: "Sultan" }])
    for (const typ of ["text", "tel"]) assert.notEqual(rolle(typ, o), "otp", `${typ} ${JSON.stringify(o)}`);
});
test("Sicherheitscode: Karte oder Zwei-Faktor", () => {
  assert.deepEqual(zuordnen([f("tel", { ac: "cc-number" }), f("tel", { label: "Sicherheitscode" })]), ["number", "cvv"]);
  assert.equal(rolle("tel", { label: "Sicherheitscode", laenge: 3 }), "cvv");
  assert.equal(rolle("tel", { label: "Sicherheitscode", laenge: 6 }), "otp");
  assert.equal(rolle("text", { name: "security_code" }), "otp");
  assert.equal(rolle("text", { name: "cvv" }), "cvv");
});
test("verdecktes Codefeld bekommt nie das Passwort", () => {
  assert.deepEqual(zuordnen([f("password", { name: "otp" })]), ["otp"]);
  assert.deepEqual(zuordnen([f("text", { name: "user" }), f("password", { name: "pass" }), f("password", { name: "tan" })]), ["user", "password", "otp"]);
  assert.deepEqual(zuordnen([f("password", { name: "passcode" })]), ["password"]);
});
test("ein Kästchen je Ziffer", () => {
  const k = [1, 2, 3, 4, 5, 6].map(n => f("tel", { laenge: 1, name: `c${n}` })), w = { otp: "123 456" };
  assert.deepEqual(zuordnen(k), Array(6).fill("otp"));
  assert.equal(k.map(x => wertFuer("otp", x, w)).join(""), "123456");
  assert.equal(wertFuer("otp", k[0], { otp: "12345678" }), null);
  assert.deepEqual(zuordnen([1, 2, 3].map(() => f("tel", { laenge: 1 }))), [null, null, null]);
});
test("Android nutzt dieselben Muster", () => {
  const js = readFileSync(new URL("./seite/felder.js", import.meta.url), "utf8");
  const kt = readFileSync(new URL("../../android/app/src/main/kotlin/de/physikalis/cardfold/rs/CardfoldAutofillService.kt", import.meta.url), "utf8");
  for (const n of ["CODE_STARK", "CODE_SCHWACH", "CODE_PRUEF", "CODE_NICHT"])
    assert.equal(kt.match(new RegExp(`${n} = Regex\\("""(.*?)"""\\)`))[1], js.match(new RegExp(`${n} = /(.*)/;`))[1], n);
});
test("Kartenformular", () => {
  assert.deepEqual(zuordnen([f("tel", { ac: "cc-number" }), f("select", { name: "expMonth" }), f("select", { name: "expYear" }), f("password", { name: "cvc" }), f("text", { label: "Karteninhaber" })]),
    ["number", "month", "year", "cvv", "holder"]);
  assert.deepEqual(zuordnen([f("text", { hinweis: "Kartennummer" }), f("text", { hinweis: "MM/JJ" })]), ["number", "exp"]);
});
test("Kartennummer in Gruppen", () => {
  const g = (...l) => l.map((laenge, i) => f("tel", { laenge, name: `cardnumber${i + 1}` })), fuelle = (l, number) => { zuordnen(l); return l.map(x => wertFuer("number", x, { number })); };
  const vier = [...g(4, 4, 4, 4), f("tel", { laenge: 2, hinweis: "MM" }), f("tel", { laenge: 2, hinweis: "JJ" }), f("tel", { laenge: 4, name: "cvv" })];
  assert.deepEqual(zuordnen(vier), ["number", "number", "number", "number", "month", "year", "cvv"]);
  assert.deepEqual(fuelle(g(4, 4, 4, 4), "4111 1111 2222 3333"), ["4111", "1111", "2222", "3333"]);
  assert.deepEqual(fuelle(g(4, 6, 5), "378282246310005"), ["3782", "822463", "10005"]);
  assert.deepEqual(fuelle(g(4, 4, 4, 4, 3), "4111111122223333"), ["4111", "1111", "2222", "3333", null]);
  assert.deepEqual(fuelle(g(4, 4, 4, 4), "6304000000000000000"), [null, null, null, null]);
  // Nur das erste Feld ist benannt
  assert.deepEqual(zuordnen([f("text", { laenge: 4, label: "Kartennummer" }), ...[2, 3, 4].map(n => f("text", { laenge: 4, id: `n${n}` })), f("text", { laenge: 3, name: "cvc" })]), ["number", "number", "number", "number", "cvv"]);
  assert.deepEqual(zuordnen([f("tel", { ac: "cc-number", laenge: 19 }), f("tel", { laenge: 4, name: "plz" })]), ["number", null]);
});
test("Ablauf als MM und JJ", () => {
  const w = { exp: "08/2029" }, l = [f("text", { ac: "cc-number" }), f("text", { hinweis: "MM", laenge: 2 }), f("text", { hinweis: "JJJJ", laenge: 4 })];
  const r = zuordnen(l);
  assert.deepEqual(r, ["number", "month", "year"]);
  assert.deepEqual([wertFuer("month", l[1], w), wertFuer("year", l[2], w)], ["08", "2029"]);
  assert.deepEqual(zuordnen([f("text", { label: "MM" }), f("text", { label: "YY" })]), ["month", "year"]);
  assert.deepEqual(zuordnen([f("text", { label: "MM" })]), [null]);
});
test("Ablaufdatum", () => {
  for (const t of ["08/2029", "08/29", "8/29", "2029-08", "2029-08-31", "31.08.2029"]) assert.deepEqual(ablauf(t), ["08", "2029"], t);
  for (const t of ["", "13/29", "bald"]) assert.equal(ablauf(t), null, t);
  const w = { exp: "08/2029", number: "4111 1111 1111 1111", cvv: "123" };
  assert.equal(wertFuer("exp", { hinweis: "MM/JJ" }, w), "08/29");
  assert.equal(wertFuer("exp", { hinweis: "MM/YYYY" }, w), "08/2029");
  assert.equal(wertFuer("exp", { laenge: 4 }, w), "0829");
  assert.equal(wertFuer("exp", { typ: "month" }, w), "2029-08");
  assert.equal(wertFuer("year", { laenge: 2 }, w), "29");
  assert.equal(wertFuer("year", { hinweis: "JJJJ" }, w), "2029");
  assert.equal(wertFuer("number", { laenge: 16 }, w), "4111111111111111");
  assert.equal(wertFuer("number", { laenge: 4 }, w), null);
  assert.equal(wertFuer("password", {}, w), null);
});
test("Aufklapplisten", () => {
  assert.equal(auswahl([{ wert: "", text: "Monat" }, { wert: "7", text: "07" }, { wert: "8", text: "08" }], "08"), "8");
  assert.equal(auswahl([{ wert: "0", text: "01 - Januar" }, { wert: "7", text: "08 - August" }, { wert: "8", text: "09 - September" }], "08"), "7");
  assert.equal(auswahl([{ wert: "28", text: "2028" }, { wert: "29", text: "2029" }], "2029"), "29");
  assert.equal(auswahl([{ wert: "01", text: "Januar" }, { wert: "02", text: "Februar" }], "02"), "02");
  assert.equal(auswahl([{ wert: "a", text: "Januar" }], "01"), null);
});
test("Kundenkarte", () => {
  assert.deepEqual(zuordnen([f("text", { label: "Mitgliedsnummer" }), f("text", { name: "lastname" })]), ["member", null]);
  assert.deepEqual(zuordnen([f("text", { label: "Loyalty card number" }), f("text", { label: "Kundenkartennummer" })]), ["member", null]);
  assert.deepEqual(zuordnen([f("text", { ac: "cc-number", name: "kundenkarte" })]), ["number"]);
  assert.deepEqual(zuordnen([f("email", { name: "membership_email" })]), ["user"]);
  assert.deepEqual(zuordnen([f("text", { name: "memberNumber" }), f("password"), f("text", { name: "loyalty" })]), ["user", "password", "member"]);
  assert.equal(wertFuer("member", {}, { member: "TSV 123 456" }), "TSV123456");
  assert.equal(wertFuer("member", { laenge: 4 }, { member: "123 456" }), null);
  assert.equal(wertFuer("user", {}, { member: "123 456" }), "123 456");
  assert.equal(wertFuer("user", {}, { user: "erika", member: "123" }), "erika");
});
test("neue Anmeldung auslesen", () => {
  const w = (typ, wert, o = {}) => f(typ, { wert, ...o });
  assert.deepEqual(anmeldung([w("email", "e@example.org"), w("password", "geheim1")]), { user: "e@example.org", pass: "geheim1" });
  assert.deepEqual(anmeldung([w("text", "Erika", { name: "vorname" }), w("text", "erika", { name: "username" }), w("password", "neu1", { ac: "new-password" }), w("password", "neu1", { ac: "new-password" })]), { user: "erika", pass: "neu1" });
  assert.deepEqual(anmeldung([w("text", "4711", { label: "Kundennummer" }), w("password", "x1")]), { user: "4711", pass: "x1" });
  // Passwort ändern: altes, neues, Wiederholung
  assert.deepEqual(anmeldung([w("password", "alt"), w("password", "neu"), w("password", "neu")]), { user: "", pass: "neu" });
  assert.deepEqual(anmeldung([w("password", "alt", { ac: "current-password" }), w("password", "neu", { ac: "new-password" })]), { user: "", pass: "neu" });
  assert.equal(anmeldung([w("text", "erika"), w("password", "")]), null);
  // Prüfziffer einer Karte ist kein Passwort
  assert.equal(anmeldung([w("tel", "4111", { ac: "cc-number" }), w("password", "123", { name: "cvc" })]), null);
});
test("Fenster: Adresse nur bei fremder Seite anbieten und vormerken", async () => {
  const lauf = async stand => {
    const k = {}, rufe = [];
    const el = id => k[id] ??= { id, hidden: true, textContent: "", disabled: false };
    runInNewContext(readFileSync(new URL("./seite/fenster.js", import.meta.url), "utf8"), {
      URL, document: { getElementById: el },
      browser: {
        i18n: { getMessage: (n, a) => [n, ...a].join("|") },
        tabs: { query: async () => [{ id: 1, url: "https://shop.example.net/x" }] },
        runtime: { sendNativeMessage: async (_, m) => { rufe.push(m); return m.was === "stand" ? stand : { ok: true }; } },
      },
    });
    await new Promise(r => setTimeout(r, 10));
    return { k, rufe };
  };
  const { k, rufe } = await lauf({ titel: "Laden", adresse: "example.org", passt: false, passwort: true, ergaenzbar: true, speichern: true });
  assert.equal(k.adresseErgaenzen.textContent, "adresseErgaenzen|Laden");
  assert.equal(k.hinweis.textContent, "fremd|example.org|shop.example.net");
  await k.adresseErgaenzen.onclick();
  assert.equal(JSON.stringify(rufe.at(-1)), JSON.stringify({ was: "adresse", seite: "shop.example.net" }));
  assert.ok(k.adresseErgaenzen.hidden && k.hinweis.textContent === "adresseVorgemerkt");
  const passend = await lauf({ titel: "Laden", adresse: "example.net", passt: true, passwort: true, ergaenzbar: false });
  assert.ok(!passend.k.adresseErgaenzen && !passend.k.ausfuellen.hidden);
});
test("Fenster: jeder Text in jeder Sprache", () => {
  const js = readFileSync(new URL("./seite/fenster.js", import.meta.url), "utf8");
  const keys = new Set([...js.matchAll(/\b(?:t|knopf)\((?:ok \? )?"(\w+)"(?: : "(\w+)")?/g)].flatMap(m => [m[1], m[2]]).filter(Boolean));
  assert.ok(keys.has("adresseVorgemerkt") && keys.has("adresseErgaenzen") && keys.has("nichtVorgemerkt"));
  for (const l of ["de", "en", "es", "fr", "it", "ja", "ko", "nl", "pl", "pt"]) {
    const m = JSON.parse(readFileSync(new URL(`./seite/_locales/${l}/messages.json`, import.meta.url), "utf8"));
    for (const k of keys) assert.ok(m[k]?.message, `${l}: ${k}`);
  }
});
