// Von App und Safari-Erweiterung benutzt: die Angaben eines Eintrags, die Cardfold für wenige Minuten freigegeben hat.
// Inhalt siehe android/rust/src/schritt.rs (safari). Eigene Datei, damit das Passwort nie in der Datei der Tastatur steht.
import Foundation

struct SafariFreigabe: Decodable {
    struct Code: Decodable { let ab: Double; let bis: Double; let wert: String }

    let titel: String
    /// Kennung des Eintrags; nur bei Anmeldungen, fehlt in Dateien älterer Fassungen.
    let id: String?
    let bis: Double
    /// Erster Rechnername des Eintrags ohne „www.“; leer, wenn er keine Adresse hat.
    let host: String
    /// Alle Rechnernamen; fehlt in Dateien älterer Fassungen.
    let hosts: [String]?
    /// Registrierbare Domains dazu (ebenso)
    let domains: [String]?
    let werte: [String: String]
    let codes: [Code]
    let passwort: String?

    static var datei: URL? { Gruppe.ordner?.appendingPathComponent("safari.json") }

    static func lesen() -> SafariFreigabe? {
        guard let d = datei, let b = try? Data(contentsOf: d), let f = try? JSONDecoder().decode(SafariFreigabe.self, from: b) else { return nil }
        guard f.bis > Date().timeIntervalSince1970 else { loeschen(); return nil }
        return f
    }

    /// Nur in der App: ausschließlich bei entsperrtem Gerät lesbar, in keiner Sicherung.
    static func ablegen(_ json: Data) -> Bool {
        guard var d = datei, (try? json.write(to: d, options: [.atomic, .completeFileProtection])) != nil else { return false }
        var r = URLResourceValues()
        r.isExcludedFromBackup = true
        try? d.setResourceValues(r)
        return true
    }

    static func loeschen() { if let d = datei { try? FileManager.default.removeItem(at: d) } }

    /// Gehört die Seite zu einer Adresse des Eintrags (derselbe Rechner, eine Unterseite oder dieselbe Domain)?
    func passt(_ seite: String) -> Bool {
        let s = seite.lowercased()
        return Adressen.guete(hosts ?? [host], domains, s.hasPrefix("www.") ? String(s.dropFirst(4)) : s) > 0
    }

    /// Alles für die Seite; das Passwort und der Zwei-Faktor-Code nur bei passender Adresse.
    func fuer(_ seite: String) -> [String: String] {
        var w = werte
        guard passt(seite) else { return w }
        w["password"] = passwort
        let t = Date().timeIntervalSince1970
        w["otp"] = codes.first { $0.ab <= t && t < $0.bis }?.wert
        return w
    }
}
