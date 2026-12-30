// Von App und Tastatur benutzt: die Felder eines Eintrags, die Cardfold für wenige Minuten freigegeben hat.
// Inhalt siehe android/rust/src/schritt.rs. Die Tastatur läuft ohne „Vollen Zugriff“ und kann hier nur lesen.
import Foundation

struct Freigabe: Decodable {
    struct Code: Decodable { let ab: Double; let bis: Double; let wert: String }

    struct Feld: Decodable {
        let name: String
        let wert: String?
        let codes: [Code]?

        /// Wert zum Einsetzen; beim Zwei-Faktor-Code der gerade gültige.
        func jetzt(_ t: Double) -> String? { wert ?? codes?.first { $0.ab <= t && t < $0.bis }?.wert }
    }

    let titel: String
    let bis: Double
    let felder: [Feld]
    let passwort: Bool

    static var datei: URL? { Gruppe.ordner?.appendingPathComponent("schritt.json") }

    /// Gültige Freigabe; nil, wenn es keine gibt oder ihre Zeit um ist.
    static func lesen() -> Freigabe? {
        guard let d = datei, let b = try? Data(contentsOf: d), let f = try? JSONDecoder().decode(Freigabe.self, from: b),
              f.bis > Date().timeIntervalSince1970 else { return nil }
        return f
    }

    /// Nur in der App: Die Datei ist ausschließlich bei entsperrtem Gerät lesbar und kommt in keine Sicherung.
    static func ablegen(_ json: Data) -> Bool {
        guard var d = datei, (try? json.write(to: d, options: [.atomic, .completeFileProtection])) != nil else { return false }
        var r = URLResourceValues()
        r.isExcludedFromBackup = true
        try? d.setResourceValues(r)
        return true
    }

    static func loeschen() { if let d = datei { try? FileManager.default.removeItem(at: d) } }
}
