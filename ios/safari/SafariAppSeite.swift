// App-Seite der Safari-Erweiterung: Funktionen für Rust (android/rust/src/ios.rs). Ohne diese Datei gelten die Ersatzfunktionen in bruecke.m.
import CryptoKit
import UIKit

/// Freigabe endet, sobald Cardfold wieder geöffnet wird.
private let aufraeumen: Void = {
    SafariFreigabe.loeschen()
    NotificationCenter.default.addObserver(forName: UIApplication.willEnterForegroundNotification, object: nil, queue: .main) { _ in SafariFreigabe.loeschen() }
    _ = eingangSchluessel()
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

// MARK: Eingang vorgemerkter Anmeldungen

/// Privater Schlüssel des Eingangs: nur im Schlüsselbund der App, nur auf diesem Gerät, nur bei entsperrtem Gerät.
/// Beim ersten Mal angelegt; der öffentliche Teil liegt für die Erweiterungen im gemeinsamen Ordner.
private func eingangSchluessel() -> Curve25519.KeyAgreement.PrivateKey? {
    guard let o = Eingang.ordner, let datei = Eingang.schluesseldatei else { return nil }
    let eintrag: [CFString: Any] = [kSecClass: kSecClassGenericPassword, kSecAttrService: "de.physikalis.cardfold.eingang", kSecAttrAccount: "privat"]
    var r: CFTypeRef?
    let stand = SecItemCopyMatching(eintrag.merging([kSecReturnData: true]) { $1 } as CFDictionary, &r)
    var k = (r as? Data).flatMap { try? Curve25519.KeyAgreement.PrivateKey(rawRepresentation: $0) }
    if k == nil {
        // Nur anlegen, wenn wirklich keiner da ist (nicht, weil das Gerät gerade gesperrt ist).
        guard stand == errSecItemNotFound || stand == errSecSuccess else { return nil }
        let neu = Curve25519.KeyAgreement.PrivateKey()
        SecItemDelete(eintrag as CFDictionary)
        let s = SecItemAdd(eintrag.merging([kSecAttrAccessible: kSecAttrAccessibleWhenUnlockedThisDeviceOnly, kSecValueData: neu.rawRepresentation]) { $1 } as CFDictionary, nil)
        guard s == errSecSuccess else { return nil }
        k = neu
    }
    guard let pub = k?.publicKey.rawRepresentation, (try? Data(contentsOf: datei)) != pub else { return k }
    try? FileManager.default.createDirectory(at: o, withIntermediateDirectories: true)
    var ordner = o, werte = URLResourceValues()
    werte.isExcludedFromBackup = true
    try? ordner.setResourceValues(werte)
    try? pub.write(to: datei, options: .atomic)
    return k
}

/// Vorgemerkte Anmeldungen als JSON-Liste, älteste zuerst. Unlesbares (Schlüssel verloren) wird gelöscht.
@_cdecl("cf_eingang_lesen")
public func cfEingangLesen() -> UnsafeMutablePointer<CChar>? {
    let dateien = Eingang.dateien()
    guard !dateien.isEmpty, let k = eingangSchluessel() else { return strdup("[]") }
    var liste: [Eingang.Anmeldung] = []
    for u in dateien {
        guard let d = try? Data(contentsOf: u) else { continue }   // Gerät gerade gesperrt
        guard let klar = try? Eingang.oeffnen(d, mit: k), var a = try? JSONDecoder().decode(Eingang.Anmeldung.self, from: klar) else {
            try? FileManager.default.removeItem(at: u)
            continue
        }
        a.id = u.deletingPathExtension().lastPathComponent
        liste.append(a)
    }
    liste.sort { $0.zeit < $1.zeit }
    let j = (try? JSONEncoder().encode(liste)).flatMap { String(data: $0, encoding: .utf8) }
    return strdup(j ?? "[]")
}

@_cdecl("cf_eingang_weg")
public func cfEingangWeg(_ id: UnsafePointer<CChar>?) {
    guard let id = id else { return }
    let name = String(cString: id)
    for u in Eingang.dateien() where u.deletingPathExtension().lastPathComponent == name { try? FileManager.default.removeItem(at: u) }
}
