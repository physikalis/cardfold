// App-Seite der Tastatur: Funktionen für Rust (android/rust/src/ios.rs). Ohne diese Datei gelten die Ersatzfunktionen in bruecke.m.
import UIKit

/// Freigabe endet, sobald Cardfold wieder geöffnet wird.
private let aufraeumen: Void = {
    Freigabe.loeschen()
    NotificationCenter.default.addObserver(forName: UIApplication.willEnterForegroundNotification, object: nil, queue: .main) { _ in Freigabe.loeschen() }
}()

/// Beim Start der App aufgerufen: alte Freigabe löschen. true, wenn die Tastatur mitgeliefert und die Ablage erreichbar ist.
@_cdecl("cf_schritt_da")
public func cfSchrittDa() -> Bool {
    _ = aufraeumen
    guard Gruppe.ordner != nil, let p = Bundle.main.builtInPlugInsURL else { return false }
    return FileManager.default.fileExists(atPath: p.appendingPathComponent("CardfoldTastatur.appex").path)
}

@_cdecl("cf_schritt_ablegen")
public func cfSchrittAblegen(_ json: UnsafePointer<CChar>?) -> Bool {
    guard let json = json else { return false }
    return Freigabe.ablegen(Data(String(cString: json).utf8))
}
