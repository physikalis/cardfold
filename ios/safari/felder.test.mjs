// node --test ios/safari/
import test from "node:test";
import assert from "node:assert/strict";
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
test("Zwei-Faktor-Code", () => {
  assert.deepEqual(zuordnen([f("text", { ac: "one-time-code" })]), ["otp"]);
  assert.deepEqual(zuordnen([f("tel", { name: "otp" })]), ["otp"]);
  assert.deepEqual(zuordnen([f("text", { name: "hotpot" })]), [null]);
});
test("Kartenformular", () => {
  assert.deepEqual(zuordnen([f("tel", { ac: "cc-number" }), f("select", { name: "expMonth" }), f("select", { name: "expYear" }), f("password", { name: "cvc" }), f("text", { label: "Karteninhaber" })]),
    ["number", "month", "year", "cvv", "holder"]);
  assert.deepEqual(zuordnen([f("text", { hinweis: "Kartennummer" }), f("text", { hinweis: "MM/JJ" })]), ["number", "exp"]);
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
