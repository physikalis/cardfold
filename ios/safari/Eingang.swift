// Neue Anmeldungen aus Safari-Erweiterung und AutoFill für die App vormerken. Die Erweiterungen kennen nur den öffentlichen
// Schlüssel; lesen kann die Dateien allein die App (privater Schlüssel in ihrem Schlüsselbund, SafariAppSeite.swift).
// Nach dem Entsperren fragt Cardfold, was damit geschehen soll (android/rust/src/eingang.rs).
import CryptoKit
import Foundation

enum Eingang {
    struct Anmeldung: Codable, Equatable {
        var id = ""
        let seite: String
        let user: String
        let pass: String
        let zeit: Double
        /// Kennung des Eintrags, der nur die Adresse `seite` bekommen soll; dann ohne Passwort
        var eintrag: String? = nil
    }

    private static let zweck = Data("cardfold-eingang-1".utf8)
    private static let hoechstens = 50

    // MARK: Verschlüsselung (geprüft in autofill/probe/main.swift)

    private static func schluessel(_ s: SharedSecret, _ einmal: Data, _ empfaenger: Data) -> SymmetricKey {
        s.hkdfDerivedSymmetricKey(using: SHA256.self, salt: einmal + empfaenger, sharedInfo: zweck, outputByteCount: 32)
    }

    static func versiegeln(_ klar: Data, fuer empfaenger: Data) throws -> Data {
        let ziel = try Curve25519.KeyAgreement.PublicKey(rawRepresentation: empfaenger)
        let einmal = Curve25519.KeyAgreement.PrivateKey()
        let kopf = einmal.publicKey.rawRepresentation
        let k = schluessel(try einmal.sharedSecretFromKeyAgreement(with: ziel), kopf, empfaenger)
        return kopf + (try ChaChaPoly.seal(klar, using: k).combined)
    }

    static func oeffnen(_ d: Data, mit privat: Curve25519.KeyAgreement.PrivateKey) throws -> Data {
        guard d.count > 32 else { throw CryptoKitError.incorrectParameterSize }
        let kopf = Data(d.prefix(32))
        let k = schluessel(try privat.sharedSecretFromKeyAgreement(with: try Curve25519.KeyAgreement.PublicKey(rawRepresentation: kopf)), kopf, privat.publicKey.rawRepresentation)
        return try ChaChaPoly.open(try ChaChaPoly.SealedBox(combined: Data(d.dropFirst(32))), using: k)
    }

    // MARK: Ablage

    static var ordner: URL? { Gruppe.ordner?.appendingPathComponent("eingang", isDirectory: true) }
    static var schluesseldatei: URL? { ordner?.appendingPathComponent("schluessel.pub") }

    /// Die App hat ihren Schlüssel schon hinterlegt.
    static var bereit: Bool { schluesseldatei.map { FileManager.default.fileExists(atPath: $0.path) } ?? false }

    static func dateien() -> [URL] {
        guard let o = ordner else { return [] }
        return ((try? FileManager.default.contentsOfDirectory(at: o, includingPropertiesForKeys: nil)) ?? []).filter { $0.pathExtension == "neu" }
    }

    static func ablegen(seite: String, user: String, pass: String, eintrag: String? = nil) -> Bool {
        guard !seite.isEmpty, !pass.isEmpty || eintrag != nil, seite.count < 300, user.count < 1000, pass.count < 4000, dateien().count < hoechstens,
              let o = ordner, let s = schluesseldatei, let pub = try? Data(contentsOf: s) else { return false }
        let a = Anmeldung(seite: seite.lowercased(), user: user, pass: pass, zeit: Date().timeIntervalSince1970, eintrag: eintrag)
        guard let klar = try? JSONEncoder().encode(a), let d = try? versiegeln(klar, fuer: pub) else { return false }
        return (try? d.write(to: o.appendingPathComponent(UUID().uuidString + ".neu"), options: [.atomic, .completeFileProtection])) != nil
    }
}
