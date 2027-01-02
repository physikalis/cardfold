// Prüft Kern.swift und Eingang.swift auf dem Mac:
// swiftc -o probe ios/widget/Gruppe.swift ios/safari/Eingang.swift ios/autofill/Kern.swift ios/autofill/probe/main.swift && ./probe
import CryptoKit
import Foundation

var fehler = 0
func pruefe(_ ok: Bool, _ was: String) { if !ok { fehler += 1; print("FEHLER: \(was)") } }
func scheitert(_ was: String, _ f: () throws -> Void) { do { try f(); pruefe(false, was) } catch {} }

// Ablage: öffnen nur mit richtigem Passwort und demselben Gerät, nichts im Klartext
let json = Data(#"[{"id":"a","titel":"Seite","host":"example.org","user":"erika","pass":"Streng-Geheim-7","otp":null},{"id":"b","titel":"Ä","host":"","user":"","pass":"","otp":{"geheim":"JBSWY3DPEHPK3PXP","schritt":30,"stellen":6,"steam":false,"art":1}}]"#.utf8)
let geraet = Data(repeating: 7, count: 32), daten = Data(repeating: 9, count: 32)
let datei = try AutofillKern.versiegeln(json, passwort: "Prüf-Wort", geraet: geraet, datenschluessel: daten, runden: 1000)
pruefe(try AutofillKern.datenschluessel(datei, passwort: "Prüf-Wort", geraet: geraet) == daten, "Datenschlüssel")
let liste = try AutofillKern.oeffnen(datei, datenschluessel: daten)
pruefe(liste.count == 2 && liste[0].pass == "Streng-Geheim-7" && liste[1].otp?.stellen == 6, "Liste")
scheitert("falsches Passwort öffnet") { _ = try AutofillKern.datenschluessel(datei, passwort: "Prüf-Wort2", geraet: geraet) }
scheitert("anderes Gerät öffnet") { _ = try AutofillKern.datenschluessel(datei, passwort: "Prüf-Wort", geraet: Data(repeating: 8, count: 32)) }
scheitert("leeres Passwort erlaubt") { _ = try AutofillKern.versiegeln(json, passwort: "", geraet: geraet, datenschluessel: daten, runden: 1000) }
scheitert("falscher Schlüssel öffnet") { _ = try AutofillKern.oeffnen(datei, datenschluessel: geraet) }
// Ablage einer älteren Fassung ohne „hosts“ (oben) und mit mehreren Adressen
pruefe(liste[0].rechner == ["example.org"] && liste[1].rechner.isEmpty && liste[0].guete("login.example.org") == 2, "alte Ablage")
let mehrere = try JSONDecoder().decode([AutofillKern.Anmeldung].self, from: Data(#"[{"id":"a","titel":"Seite","host":"example.org","hosts":["example.org","konto.example.net"],"domains":["example.org","example.net"],"user":"erika","pass":"p","otp":null}]"#.utf8))
pruefe(mehrere[0].guete("konto.example.net") == 3 && mehrere[0].guete("shop.example.net") == 1 && mehrere[0].guete("example.com") == 0, "mehrere Adressen")
let text = String(decoding: datei, as: UTF8.self)
pruefe(!text.contains("Streng") && !text.contains("example.org"), "Klartext in der Datei")
let vorher = Date()
_ = try AutofillKern.versiegeln(json, passwort: "x", geraet: geraet, datenschluessel: daten)
print(String(format: "Ableitung mit %d Runden: %.0f ms", AutofillKern.runden, Date().timeIntervalSince(vorher) * 1000))

// Adressen
for (h, d, s, g) in [(["example.org"], ["example.org"], "example.org", 3), (["example.org"], ["example.org"], "login.example.org", 2), (["login.example.org"], ["example.org"], "example.org", 1),
                     (["login.example.org"], ["example.org"], "shop.example.org", 1), (["login.example.org", "shop.example.org"], ["example.org"], "shop.example.org", 3), (["example.org"], ["example.org"], "badexample.org", 0),
                     (["github.io"], [], "andere.github.io", 0), (["eine.github.io"], ["eine.github.io"], "andere.github.io", 0), (["nas"], [], "nas", 3), ([], [], "example.org", 0), ([], [], "", 0)] as [([String], [String], String, Int)] {
    pruefe(Adressen.guete(h, d, s) == g, "Güte \(h) / \(s)")
}
// ohne Domains (ältere Ablage): gleicher Rechner und Unterseiten
for (h, s, g) in [("example.org", "example.org", 3), ("example.org", "login.example.org", 2), ("login.example.org", "shop.example.org", 0), ("org", "example.org", 0)] { pruefe(Adressen.guete([h], nil, s) == g, "alt \(h) / \(s)") }
for (a, b) in [("https://www.Example.org:8443/x?y=1", "example.org"), ("example.org", "example.org"), ("www.example.org", "example.org"), ("", "")] { pruefe(AutofillKern.rechner(a) == b, "Rechner \(a)") }

// Zwei-Faktor-Codes: Prüfwerte aus RFC 6238, Anhang B
func otp(_ g: String, _ art: Int) -> AutofillKern.Otp { .init(geheim: g, schritt: 30, stellen: 8, steam: false, art: art) }
let s1 = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ", s256 = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZA"
let s512 = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNA"
for (z, a, b, c) in [(59.0, "94287082", "46119246", "90693936"), (1_111_111_109.0, "07081804", "68084774", "25091201"), (20_000_000_000.0, "65353130", "77737706", "47863826")] {
    pruefe(AutofillKern.code(otp(s1, 1), zeit: z) == a, "SHA-1 \(z)")
    pruefe(AutofillKern.code(otp(s256, 256), zeit: z) == b, "SHA-256 \(z)")
    pruefe(AutofillKern.code(otp(s512, 512), zeit: z) == c, "SHA-512 \(z)")
}
let steam = AutofillKern.code(.init(geheim: s1, schritt: 30, stellen: 5, steam: true, art: 1), zeit: 59)
pruefe(steam?.count == 5, "Steam")
pruefe(AutofillKern.code(otp("!!", 1), zeit: 59) == nil, "ungültiges Geheimnis")

// Eingang: nur der Empfänger liest
let k = Curve25519.KeyAgreement.PrivateKey(), fremd = Curve25519.KeyAgreement.PrivateKey()
let neu = Data("Anmeldung mit Streng-Geheim-7".utf8)
let ohne = try JSONDecoder().decode(Eingang.Anmeldung.self, from: Data(#"{"id":"1","seite":"example.org","user":"erika","pass":"p","zeit":1}"#.utf8))
let mit = Eingang.Anmeldung(seite: "example.org", user: "erika", pass: "", zeit: 1, eintrag: "u1")
pruefe(try ohne.eintrag == nil && JSONDecoder().decode(Eingang.Anmeldung.self, from: JSONEncoder().encode(mit)) == mit, "Eingang mit Kennung")
let v = try Eingang.versiegeln(neu, fuer: k.publicKey.rawRepresentation)
pruefe(try Eingang.oeffnen(v, mit: k) == neu, "Eingang")
pruefe(try Eingang.versiegeln(neu, fuer: k.publicKey.rawRepresentation) != v, "Eingang ohne Zufall")
scheitert("fremder Schlüssel liest den Eingang") { _ = try Eingang.oeffnen(v, mit: fremd) }
scheitert("veränderte Datei") { var x = v; x[x.count - 1] ^= 1; _ = try Eingang.oeffnen(x, mit: k) }
scheitert("zu kurze Datei") { _ = try Eingang.oeffnen(Data([1, 2]), mit: k) }

print(fehler == 0 ? "BESTANDEN" : "\(fehler) Fehler")
exit(fehler == 0 ? 0 : 1)
