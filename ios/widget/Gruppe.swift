// Gemeinsamer Ordner von App, Widget, Tastatur, Safari-Erweiterung und AutoFill.
import Foundation

enum Gruppe {
    /// Name der App-Gruppe; er gilt zugleich als Zugriffsgruppe im Schlüsselbund.
    /// Signierprogramme für kostenlose Konten hängen die Teamkennung an den Namen der Gruppe; dieselbe Kennung steht dann
    /// hinter „de.physikalis.cardfold“ in der Kennung der App bzw. ihrer Teile.
    static let name: String? = {
        let basis = "group.de.physikalis.cardfold"
        let teile = (Bundle.main.bundleIdentifier ?? "").split(separator: ".").map(String.init)
        let namen = [basis] + teile.dropFirst(3).map { basis + "." + $0 }
        return namen.first { FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: $0) != nil }
    }()

    static let ordner: URL? = name.flatMap { FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: $0) }
}

/// Gehört eine Seite zu den Adressen eines Eintrags? Gemeinsam für AutoFill und Safari, dieselbe Zuordnung wie am PC
/// (src/adressen.rs). Die registrierbaren Domains berechnet Rust; in Ablagen älterer Fassungen fehlen sie.
enum Adressen {
    /// 3 = genau dieser Rechner, 2 = Unterseite davon, 1 = gleiche registrierbare Domain, 0 = fremd
    static func guete(_ rechner: [String], _ domains: [String]?, _ seite: String) -> Int {
        if seite.isEmpty { return 0 }
        if rechner.contains(seite) { return 3 }
        let darunter = { (d: String) in seite == d || seite.hasSuffix("." + d) }
        guard (domains ?? rechner.filter { $0.contains(".") }).contains(where: darunter) else { return 0 }
        return rechner.contains(where: darunter) ? 2 : 1
    }
}
