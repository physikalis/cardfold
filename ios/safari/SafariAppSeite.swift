// App-Seite der Safari-Erweiterung: Funktionen für Rust (android/rust/src/ios.rs). Ohne diese Datei gelten die Ersatzfunktionen in bruecke.m.
import UIKit

/// Freigabe endet, sobald Cardfold wieder geöffnet wird.
private let aufraeumen: Void = {
    SafariFreigabe.loeschen()
    NotificationCenter.default.addObserver(forName: UIApplication.willEnterForegroundNotification, object: nil, queue: .main) { _ in SafariFreigabe.loeschen() }
}()

/// Beim Start der App aufgerufen. true, wenn die Erweiterung mitgeliefert und die Ablage erreichbar ist.
@_cdecl("cf_safari_da")
public func cfSafariDa() -> Bool {
    _ = aufraeumen
    guard Gruppe.ordner != nil, let p = Bundle.main.builtInPlugInsURL else { return false }
    return FileManager.default.fileExists(atPath: p.appendingPathComponent("CardfoldSafari.appex").path)
}

@_cdecl("cf_safari_ablegen")
public func cfSafariAblegen(_ json: UnsafePointer<CChar>?) -> Bool {
    guard let json = json else { return false }
    return SafariFreigabe.ablegen(Data(String(cString: json).utf8))
}
