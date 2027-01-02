// App-Seite des Apple-AutoFill: Funktionen für Rust (android/rust/src/ios.rs). Ohne diese Datei gelten die Ersatzfunktionen in bruecke.m.
// Ablage und Vorschläge entstehen nur, wenn Cardfold in den iOS-Einstellungen zum Ausfüllen eingeschaltet ist; sonst wird beides gelöscht.
import AuthenticationServices
import CryptoKit
import UIKit

private let schlange = DispatchQueue(label: "de.physikalis.cardfold.autofill", qos: .utility)
private var stand: Int32 = 1
/// Prüfsumme des zuletzt geschriebenen Stands, damit gleiche Daten nicht noch einmal verschlüsselt werden (nur in `schlange`).
private var zuletzt: SHA256.Digest?

private func leeren() {
    zuletzt = nil
    AutofillAblage.loeschen()
    ASCredentialIdentityStore.shared.removeAllCredentialIdentities(nil)
}

private func standHolen(_ danach: @escaping (Bool) -> Void) {
    ASCredentialIdentityStore.shared.getState { s in
        let an = s.isEnabled
        DispatchQueue.main.async { stand = an ? 2 : 1 }
        danach(an)
    }
}

/// 0 = nicht enthalten, 1 = in iOS ausgeschaltet, 2 = eingeschaltet.
@_cdecl("cf_autofill_stand")
public func cfAutofillStand() -> Int32 {
    guard #available(iOS 17.0, *), Gruppe.ordner != nil, let p = Bundle.main.builtInPlugInsURL,
          FileManager.default.fileExists(atPath: p.appendingPathComponent("CardfoldAutofill.appex").path) else { return 0 }
    standHolen { an in if !an { schlange.async { leeren() } } }
    return stand
}

@_cdecl("cf_autofill_ablegen")
public func cfAutofillAblegen(_ json: UnsafePointer<CChar>?, _ passwort: UnsafePointer<CChar>?, _ bio: Bool, _ tresor: UnsafePointer<CChar>?) {
    guard #available(iOS 17.0, *), let json = json, let passwort = passwort else { return }
    let liste = Data(String(cString: json).utf8), pw = String(cString: passwort), name = tresor.map { String(cString: $0) } ?? ""
    standHolen { an in
        schlange.async {
            guard an else { leeren(); return }
            var h = SHA256()
            for d in [liste, Data([0]), Data(pw.utf8), Data([bio ? 1 : 0]), Data(name.utf8)] { h.update(data: d) }
            let summe = h.finalize()
            guard summe != zuletzt || !AutofillAblage.vorhanden else { return }
            guard let eintraege = try? JSONDecoder().decode([AutofillKern.Anmeldung].self, from: liste),
                  AutofillAblage.schreiben(liste, passwort: pw, bio: bio) else { leeren(); return }
            AutofillAblage.tresor = name
            zuletzt = summe
            vorschlagen(eintraege)
        }
    }
}

/// iOS bekommt für die Vorschläge über der Tastatur nur Adresse, Benutzername und Kennung des Eintrags, nie das Passwort.
@available(iOS 17.0, *)
private func vorschlagen(_ liste: [AutofillKern.Anmeldung]) {
    var v: [any ASCredentialIdentity] = []
    for (a, host) in liste.flatMap({ a in a.rechner.map { (a, $0) } }) where host.contains(".") {
        let dienst = ASCredentialServiceIdentifier(identifier: host, type: .domain)
        if !a.pass.isEmpty { v.append(ASPasswordCredentialIdentity(serviceIdentifier: dienst, user: a.user.isEmpty ? a.titel : a.user, recordIdentifier: a.id)) }
        if #available(iOS 18.0, *), a.otp != nil {
            v.append(ASOneTimeCodeCredentialIdentity(serviceIdentifier: dienst, label: a.user.isEmpty ? a.titel : a.user, recordIdentifier: a.id))
        }
    }
    ASCredentialIdentityStore.shared.replaceCredentialIdentities(v, completion: nil)
}

@_cdecl("cf_autofill_weg")
public func cfAutofillWeg() { schlange.async { leeren() } }

@_cdecl("cf_autofill_einstellungen")
public func cfAutofillEinstellungen() {
    guard #available(iOS 17.0, *) else { return }
    ASSettingsHelper.openCredentialProviderAppSettings(completionHandler: nil)
}
