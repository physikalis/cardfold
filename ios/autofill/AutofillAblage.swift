// Verschlüsselte Ablage des Apple-AutoFill in der App-Gruppe und ihre Schlüssel im gemeinsamen Schlüsselbund.
import CryptoKit
import Foundation
import LocalAuthentication
import Security

enum AutofillAblage {
    static var datei: URL? { Gruppe.ordner?.appendingPathComponent("autofill.daten") }
    private static var namensdatei: URL? { Gruppe.ordner?.appendingPathComponent("autofill.tresor") }

    /// Name des Tresors, aus dem die Ablage stammt: Die Erweiterung sagt damit, welches Hauptpasswort gemeint ist.
    static var tresor: String {
        get { namensdatei.flatMap { try? String(contentsOf: $0, encoding: .utf8) } ?? "" }
        set { if let u = namensdatei { try? Data(newValue.utf8).write(to: u, options: [.atomic, .completeFileProtection]) } }
    }

    private static func eintrag(_ konto: String) -> [CFString: Any]? {
        guard let g = Gruppe.name else { return nil }
        return [kSecClass: kSecClassGenericPassword, kSecAttrService: "de.physikalis.cardfold.autofill", kSecAttrAccount: konto, kSecAttrAccessGroup: g]
    }

    private static func lesen(_ konto: String, _ zusatz: [CFString: Any] = [:]) -> Data? {
        guard let e = eintrag(konto) else { return nil }
        var r: CFTypeRef?
        let s = SecItemCopyMatching(e.merging([kSecReturnData: true]) { $1 }.merging(zusatz) { $1 } as CFDictionary, &r)
        return s == errSecSuccess ? r as? Data : nil
    }

    // MARK: Erweiterung

    static var vorhanden: Bool { datei.map { FileManager.default.fileExists(atPath: $0.path) } ?? false }

    /// Lässt sich die Ablage mit Touch ID bzw. Face ID öffnen? Fragt nicht nach dem Finger.
    static var mitBiometrie: Bool {
        guard let e = eintrag("daten") else { return false }
        let k = LAContext()
        k.interactionNotAllowed = true
        let s = SecItemCopyMatching(e.merging([kSecUseAuthenticationContext: k]) { $1 } as CFDictionary, nil)
        return s == errSecSuccess || s == errSecInteractionNotAllowed
    }

    /// Nicht auf dem Hauptfaden aufrufen: rechnet spürbar bzw. wartet auf den Schlüsselbund.
    static func oeffnen(passwort: String) throws -> [AutofillKern.Anmeldung] {
        guard let u = datei, let d = try? Data(contentsOf: u), let g = lesen("geraet") else { throw AutofillKern.Fehler.daten }
        return try AutofillKern.oeffnen(d, datenschluessel: try AutofillKern.datenschluessel(d, passwort: passwort, geraet: g))
    }

    /// `kontext` hat die Abfrage schon bestanden.
    static func oeffnen(kontext: LAContext) throws -> [AutofillKern.Anmeldung] {
        guard let u = datei, let d = try? Data(contentsOf: u), let k = lesen("daten", [kSecUseAuthenticationContext: kontext]) else { throw AutofillKern.Fehler.daten }
        return try AutofillKern.oeffnen(d, datenschluessel: k)
    }

    // MARK: App

    private static func zufall() -> Data { SymmetricKey(size: .bits256).withUnsafeBytes { Data($0) } }

    static func schreiben(_ liste: Data, passwort: String, bio: Bool) -> Bool {
        guard var u = datei, let eg = eintrag("geraet"), let ed = eintrag("daten") else { return false }
        var geraet = lesen("geraet")
        if geraet == nil {
            let neu = zufall()
            SecItemDelete(eg as CFDictionary)
            guard SecItemAdd(eg.merging([kSecAttrAccessible: kSecAttrAccessibleWhenUnlockedThisDeviceOnly, kSecValueData: neu]) { $1 } as CFDictionary, nil) == errSecSuccess else { return false }
            geraet = neu
        }
        let k = zufall()
        guard let g = geraet, let d = try? AutofillKern.versiegeln(liste, passwort: passwort, geraet: g, datenschluessel: k) else { return false }
        SecItemDelete(ed as CFDictionary)
        guard (try? d.write(to: u, options: [.atomic, .completeFileProtection])) != nil else { return false }
        var r = URLResourceValues()
        r.isExcludedFromBackup = true
        try? u.setResourceValues(r)
        // Kommt ein Finger oder Gesicht dazu, macht iOS den Eintrag ungültig; dann bleibt das Hauptpasswort.
        if bio, let z = SecAccessControlCreateWithFlags(nil, kSecAttrAccessibleWhenPasscodeSetThisDeviceOnly, .biometryCurrentSet, nil) {
            SecItemAdd(ed.merging([kSecAttrAccessControl: z, kSecValueData: k]) { $1 } as CFDictionary, nil)
        }
        return true
    }

    static func loeschen() {
        for u in [datei, namensdatei] { if let u = u { try? FileManager.default.removeItem(at: u) } }
        for k in ["daten", "geraet"] { if let e = eintrag(k) { SecItemDelete(e as CFDictionary) } }
    }
}
