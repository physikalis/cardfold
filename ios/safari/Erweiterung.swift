// Antwortet dem Fenster der Safari-Erweiterung (seite/fenster.js).
import Foundation
import SafariServices

@objc(CardfoldErweiterung)
final class CardfoldErweiterung: NSObject, NSExtensionRequestHandling {
    func beginRequest(with context: NSExtensionContext) {
        let frage = (context.inputItems.first as? NSExtensionItem)?.userInfo?[SFExtensionMessageKey] as? [String: Any]
        let seite = frage?["seite"] as? String ?? ""
        var antwort: [String: Any] = [:]
        if let f = SafariFreigabe.lesen() {
            switch frage?["was"] as? String {
            case "stand":
                antwort = ["titel": f.titel, "adresse": f.host, "passt": f.passt(seite), "passwort": f.passwort != nil]
            case "werte":
                antwort = ["werte": f.fuer(seite)]
            default: break
            }
        }
        let a = NSExtensionItem()
        a.userInfo = [SFExtensionMessageKey: antwort]
        context.completeRequest(returningItems: [a], completionHandler: nil)
    }
}
