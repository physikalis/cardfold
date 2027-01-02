// Kern des Apple-AutoFill ohne Oberfläche und Schlüsselbund: Verschlüsselung der Ablage, Adressvergleich und
// Zwei-Faktor-Codes. Von App und Erweiterung benutzt, geprüft auf dem Mac mit probe/main.swift.
//
// Die Liste (android/rust/src/autofill.rs, apple_liste) ist mit einem zufälligen Datenschlüssel verschlüsselt. Er liegt
// zweifach vor: im Schlüsselbund hinter Touch ID bzw. Face ID (nur, wenn in Cardfold eingerichtet) und in der Datei,
// verschlüsselt mit Hauptpasswort und Geräteschlüssel zusammen. Eine kopierte Datei lässt sich deshalb auch mit dem
// Hauptpasswort nur auf diesem Gerät öffnen.
import CommonCrypto
import CryptoKit
import Foundation

enum AutofillKern {
    struct Otp: Codable, Equatable { let geheim: String; let schritt: Int; let stellen: Int; let steam: Bool; let art: Int }

    struct Anmeldung: Codable, Equatable {
        let id: String
        let titel: String
        /// Erster Rechnername ohne „www.“; leer, wenn der Eintrag keine Webadresse hat.
        let host: String
        /// Alle Rechnernamen; fehlt in Ablagen älterer Fassungen.
        let hosts: [String]?
        let user: String
        let pass: String
        let otp: Otp?

        var rechner: [String] { hosts ?? (host.isEmpty ? [] : [host]) }
        /// Beste Übereinstimmung über alle Adressen
        func guete(_ seite: String) -> Int { rechner.map { AutofillKern.guete($0, seite) }.max() ?? 0 }
    }

    struct Datei: Codable { let fassung: Int; let salz: Data; let runden: UInt32; let schluessel: Data; let daten: Data }
    enum Fehler: Error { case passwort, daten }

    static let runden: UInt32 = 600_000

    // MARK: Verschlüsselung

    private static func huelle(_ passwort: String, _ salz: Data, _ runden: UInt32, _ geraet: Data) throws -> SymmetricKey {
        let pw = Array(passwort.utf8)
        var aus = [UInt8](repeating: 0, count: 32)
        let s = pw.withUnsafeBufferPointer { p in
            p.withMemoryRebound(to: CChar.self) { q in
                CCKeyDerivationPBKDF(CCPBKDFAlgorithm(kCCPBKDF2), q.baseAddress, pw.count, [UInt8](salz), salz.count,
                                     CCPseudoRandomAlgorithm(kCCPRFHmacAlgSHA512), runden, &aus, aus.count)
            }
        }
        guard s == Int32(kCCSuccess) else { throw Fehler.passwort }
        return HKDF<SHA256>.deriveKey(inputKeyMaterial: SymmetricKey(data: aus), salt: geraet, info: Data("cardfold-autofill-1".utf8), outputByteCount: 32)
    }

    private static func zu(_ klar: Data, _ k: SymmetricKey) throws -> Data {
        guard let c = try AES.GCM.seal(klar, using: k).combined else { throw Fehler.daten }
        return c
    }

    private static func auf(_ d: Data, _ k: SymmetricKey) throws -> Data { try AES.GCM.open(try AES.GCM.SealedBox(combined: d), using: k) }

    static func versiegeln(_ liste: Data, passwort: String, geraet: Data, datenschluessel: Data, runden: UInt32 = AutofillKern.runden) throws -> Data {
        guard !passwort.isEmpty else { throw Fehler.passwort }
        let salz = SymmetricKey(size: .bits256).withUnsafeBytes { Data($0) }
        let d = Datei(fassung: 1, salz: salz, runden: runden, schluessel: try zu(datenschluessel, try huelle(passwort, salz, runden, geraet)),
                      daten: try zu(liste, SymmetricKey(data: datenschluessel)))
        return try JSONEncoder().encode(d)
    }

    /// Datenschlüssel über das Hauptpasswort; `Fehler.passwort`, wenn es nicht stimmt (oder die Datei von einem anderen Gerät ist).
    static func datenschluessel(_ datei: Data, passwort: String, geraet: Data) throws -> Data {
        guard let d = try? JSONDecoder().decode(Datei.self, from: datei), d.fassung == 1, (1...10_000_000).contains(d.runden) else { throw Fehler.daten }
        do { return try auf(d.schluessel, try huelle(passwort, d.salz, d.runden, geraet)) } catch { throw Fehler.passwort }
    }

    static func oeffnen(_ datei: Data, datenschluessel: Data) throws -> [Anmeldung] {
        guard let d = try? JSONDecoder().decode(Datei.self, from: datei), let klar = try? auf(d.daten, SymmetricKey(data: datenschluessel)) else { throw Fehler.daten }
        return try JSONDecoder().decode([Anmeldung].self, from: klar)
    }

    // MARK: Adressen

    /// Rechnername aus der Angabe von iOS (Adresse oder Domain), klein, ohne „www.“ und Port.
    static func rechner(_ s: String) -> String {
        let t = s.trimmingCharacters(in: .whitespaces).lowercased()
        let h = URLComponents(string: t.contains("://") ? t : "https://" + t)?.host ?? ""
        return h.hasPrefix("www.") ? String(h.dropFirst(4)) : h
    }

    /// 2 = derselbe Rechner oder eine Unteradresse des Eintrags, 1 = der Eintrag gehört zu einer Unteradresse der Seite, 0 = fremd.
    static func guete(_ host: String, _ seite: String) -> Int {
        guard host.contains("."), seite.contains(".") else { return host == seite && !host.isEmpty ? 2 : 0 }
        if seite == host || seite.hasSuffix("." + host) { return 2 }
        return host.hasSuffix("." + seite) ? 1 : 0
    }

    // MARK: Zwei-Faktor-Code (RFC 6238, dazu Steam Guard)

    static func base32(_ s: String) -> Data? {
        let zeichen = Array("ABCDEFGHIJKLMNOPQRSTUVWXYZ234567")
        var aus = Data(), rest: UInt32 = 0, bits = 0
        for c in s.uppercased() where c != "=" && c != " " {
            guard let w = zeichen.firstIndex(of: c) else { return nil }
            rest = (rest << 5) | UInt32(w)
            bits += 5
            if bits >= 8 { bits -= 8; aus.append(UInt8((rest >> UInt32(bits)) & 0xFF)) }
        }
        return aus.isEmpty ? nil : aus
    }

    static func code(_ o: Otp, zeit: Double) -> String? {
        guard let g = base32(o.geheim), (1...86_400).contains(o.schritt), (4...10).contains(o.stellen) || o.steam else { return nil }
        let k = SymmetricKey(data: g)
        let zaehler = withUnsafeBytes(of: (UInt64(max(0, zeit)) / UInt64(o.schritt)).bigEndian) { Data($0) }
        let m: [UInt8]
        switch o.art {
        case 256: m = Array(HMAC<SHA256>.authenticationCode(for: zaehler, using: k))
        case 512: m = Array(HMAC<SHA512>.authenticationCode(for: zaehler, using: k))
        default: m = Array(HMAC<Insecure.SHA1>.authenticationCode(for: zaehler, using: k))
        }
        let i = Int(m[m.count - 1] & 15)
        var n = UInt64(m[i] & 0x7F) << 24 | UInt64(m[i + 1]) << 16 | UInt64(m[i + 2]) << 8 | UInt64(m[i + 3])
        if o.steam {
            let z = Array("23456789BCDFGHJKMNPQRTVWXY")
            return String((0..<5).map { _ in defer { n /= UInt64(z.count) }; return z[Int(n % UInt64(z.count))] })
        }
        var teiler: UInt64 = 1
        for _ in 0..<o.stellen { teiler *= 10 }
        let t = String(n % teiler)
        return String(repeating: "0", count: max(0, o.stellen - t.count)) + t
    }
}
