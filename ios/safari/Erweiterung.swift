// Antwortet dem Fenster der Safari-Erweiterung (seite/fenster.js).
import Foundation
import SafariServices

@objc(CardfoldErweiterung)
final class CardfoldErweiterung: NSObject, NSExtensionRequestHandling {
    func beginRequest(with context: NSExtensionContext) {
        let frage = (context.inputItems.first as? NSExtensionItem)?.userInfo?[SFExtensionMessageKey] as? [String: Any]
        let text = { (k: String) in frage?[k] as? String ?? "" }
        let seite = text("seite")
        var antwort: [String: Any] = [:]
        switch text("was") {
        case "stand":
            antwort = ["speichern": Eingang.ordner != nil]
            if let f = SafariFreigabe.lesen() {
                antwort.merge(["titel": f.titel, "adresse": f.host, "passt": f.passt(seite), "passwort": f.passwort != nil]) { $1 }
            }
        case "werte":
            if let f = SafariFreigabe.lesen() { antwort = ["werte": f.fuer(seite)] }
        case "speichern":
            antwort = ["ok": Eingang.ablegen(seite: seite, user: text("user"), pass: text("pass"))]
        default: break
        }
        let a = NSExtensionItem()
        a.userInfo = [SFExtensionMessageKey: antwort]
        context.completeRequest(returningItems: [a], completionHandler: nil)
    }
}
