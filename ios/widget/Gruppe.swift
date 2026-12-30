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
