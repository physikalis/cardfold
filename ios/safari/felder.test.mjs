// node --test ios/safari/
import test from "node:test";
import assert from "node:assert/strict";
import "./seite/felder.js";
const { zuordnen, wertFuer, auswahl, ablauf } = globalThis.CardfoldFelder;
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
