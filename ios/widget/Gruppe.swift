// Gemeinsamer Ordner von App, Widget und Tastatur.
import Foundation

enum Gruppe {
    /// Signierprogramme für kostenlose Konten hängen die Teamkennung an den Namen der Gruppe; dieselbe Kennung steht dann
    /// hinter „de.physikalis.cardfold“ in der Kennung der App bzw. ihrer Teile.
    static let ordner: URL? = {
        let basis = "group.de.physikalis.cardfold"
        let teile = (Bundle.main.bundleIdentifier ?? "").split(separator: ".").map(String.init)
        let namen = [basis] + teile.dropFirst(3).map { basis + "." + $0 }
        return namen.lazy.compactMap { FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: $0) }.first
    }()
}
