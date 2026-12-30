// Von App und Widget benutzt. Das Widget zeigt den Code einer Karte auch bei gesperrtem Tresor; deshalb legt
// android/rust/src/widget.rs das fertige Bild in den gemeinsamen Ordner der App-Gruppe: widget/<token>.png und .json.
import AppIntents
import UIKit

struct CodeKarte {
    let token: String
    let name: String
    let bild: UIImage?
}

enum Ablage {
    static var gruppe: URL? { Gruppe.ordner }

    private static var ordner: URL? { gruppe?.appendingPathComponent("widget", isDirectory: true) }

    static func karte(_ token: String) -> CodeKarte? {
        guard !token.isEmpty, token.allSatisfy({ $0.isASCII && ($0.isLetter || $0.isNumber) }), let o = ordner,
              let daten = try? Data(contentsOf: o.appendingPathComponent(token + ".json")),
              let j = (try? JSONSerialization.jsonObject(with: daten)) as? [String: Any] else { return nil }
        return CodeKarte(token: token, name: j["name"] as? String ?? "", bild: UIImage(contentsOfFile: o.appendingPathComponent(token + ".png").path))
    }

    /// Karten, die sich auswählen lassen (Bild vorhanden), nach Namen sortiert.
    static func alle() -> [CodeKarte] {
        guard let o = ordner, let dateien = try? FileManager.default.contentsOfDirectory(atPath: o.path) else { return [] }
        return dateien.filter { $0.hasSuffix(".json") }
            .compactMap { karte(String($0.dropLast(5))) }
            .filter { $0.bild != nil }
            .sorted { $0.name.localizedCaseInsensitiveCompare($1.name) == .orderedAscending }
    }
}

/// Widget angetippt: iOS öffnet die App und führt das hier in der App aus.
@available(iOS 17.0, *)
struct CodeZeigen: AppIntent {
    static var title: LocalizedStringResource = "Code groß zeigen"
    static var openAppWhenRun: Bool = true
    static var isDiscoverable: Bool = false

    @Parameter(title: "Karte") var token: String

    init() {}
    init(token: String) { self.token = token }

    @MainActor
    func perform() async throws -> some IntentResult {
        #if CARDFOLD_APP
        CodeAnsicht.zeigen(token)
        #endif
        return .result()
    }
}
