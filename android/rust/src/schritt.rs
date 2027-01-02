//! „Schrittweise einfügen“: Angaben eines Eintrags nacheinander in eine andere App bringen.
//!
//! Überall gibt es dafür eine Seite mit einem Knopf je Feld; ein Tipp kopiert den Wert. Zusätzlich bekommt die
//! Cardfold-Tastatur den Eintrag für wenige Minuten, wenn sie eingeschaltet ist (Android: `Tastatur.kt`, nur im
//! Arbeitsspeicher und samt Passwort; iPhone und iPad wie folgt).
//!
//! Apps auf iOS verraten nicht, welche Angaben sie brauchen. Deshalb zeigt die Tastatur (`ios/tastatur`) nur Knöpfe mit
//! den Feldnamen dieses Eintrags; ein Tipp setzt den Wert ein. Sie bekommt nie den Tresor, sondern eine kleine Datei in der
//! App-Gruppe mit den hier ausgewählten Feldern und einer Ablaufzeit. Die Datei ist nur bei entsperrtem Gerät lesbar und
//! verschwindet, sobald Cardfold wieder geöffnet wird.
//! In Passwortfeldern lässt iOS nur die eigene Tastatur zu: Das Passwort kommt mit derselben Ablaufzeit in die
//! Zwischenablage. Andere geschützte Felder (z. B. PIN) bleiben im Tresor, sie gehören ebenfalls in solche Felder.

use crate::*;
use serde_json::{Value, json};

/// So lange zeigt die Tastatur die Felder und so lange bleibt das Passwort in der Zwischenablage.
pub(crate) const DAUER: u64 = 180;
/// Merkdatei: Die Anleitung kommt nur beim ersten Mal.
const ERKLAERT: &str = "schritt-erklaert";

/// Geschützte Felder, die in gewöhnliche Eingabefelder gehören (Bezahlformulare).
const TROTZ_SCHUTZ: [&str; 3] = ["Card Number", "CVV", "IBAN"];

/// Zeile der Detailansicht, die sich in ein Formular einsetzen lässt?
fn einsetzbar(r: &DRow) -> bool {
    let berechnet = r.key == "Passkey" || ["ff:", "esta:", "giro:"].iter().any(|p| r.key.starts_with(p));
    !berechnet && !r.copy.starts_with("androidapp://") && !matches!(r.kind.as_str(), "entry" | "url" | "totp") && !r.label.is_empty() && !r.copy.trim().is_empty()
        && (!r.secret || TROTZ_SCHUTZ.contains(&r.key.as_str()))
}

fn passwort(rows: &[DRow]) -> Option<&str> { rows.iter().find(|r| r.key == "Password" && !r.copy.is_empty()).map(|r| r.copy.as_str()) }

/// Zwei-Faktor-Codes von jetzt bis zur Ablaufzeit; das Geheimnis verlässt den Tresor nie.
fn codes(t: &totp::Totp, jetzt: u64, bis: u64) -> Vec<Value> {
    let p = t.period.max(1);
    (jetzt / p..=(bis - 1) / p).map(|n| json!({"ab": n * p, "bis": (n + 1) * p, "wert": t.code_at(n * p)})).collect()
}

/// Felder für die Tastatur bis zum Zeitpunkt `bis`; None, wenn der Eintrag nichts zum Einsetzen hat. Vom
/// Zwei-Faktor-Code stehen nur die Codes bis dahin darin, nie das Geheimnis. Das Passwort selbst bekommt nur die
/// Tastatur auf Android (`mit_passwort`), sonst steht dort nur, dass es in der Zwischenablage liegt.
pub(crate) fn freigabe(titel: &str, rows: &[DRow], otp: Option<&totp::Totp>, jetzt: u64, bis: u64, mit_passwort: bool) -> Option<Value> {
    let mut felder: Vec<Value> = vec![];
    for r in rows {
        if einsetzbar(r) || (mit_passwort && r.key == "Password" && !r.copy.is_empty()) { felder.push(json!({"name": r.label, "wert": if r.key == "Password" { r.copy.as_str() } else { r.copy.trim() }})); }
        if let (Some(t), "totp") = (otp, r.kind.as_str()) {
            felder.push(json!({"name": r.label, "codes": codes(t, jetzt, bis)}));
        }
    }
    let pw = passwort(rows).is_some();
    if felder.is_empty() && !pw { return None; }
    Some(json!({"titel": titel, "bis": bis, "felder": felder, "passwort": pw}))
}

/// Inhalt der Datei für die Safari-Erweiterung: Werte nach Rolle im Formular (`ios/safari/seite/felder.js`), dazu der
/// Rechnernamen des Eintrags (`host` = der erste, zur Anzeige). Das Passwort gibt die Erweiterung nur an Seiten dieser
/// Adressen; ohne Adresse fehlt es ganz. Mit der Kennung `id` merkt sie bei Anmeldungen eine weitere Adresse vor.
pub(crate) fn safari(titel: &str, id: &str, rows: &[DRow], otp: Option<&totp::Totp>, jetzt: u64) -> Option<Value> {
    let bis = jetzt + DAUER;
    let wert = |k: &str| rows.iter().find(|r| r.key == k && !r.copy.trim().is_empty()).map(|r| r.copy.trim());
    let hosts = autofill::rechnernamen(wert("URL").into_iter().chain(rows.iter().filter(|r| adressen::ist_weitere(&r.key)).map(|r| r.copy.as_str())));
    let mut werte = serde_json::Map::new();
    if let Some(n) = wert("Member Number").or_else(|| wert("Customer Number")) { werte.insert("member".into(), json!(n)); }
    for (rolle, k) in [("user", "UserName"), ("number", "Card Number"), ("cvv", "CVV"), ("exp", "Expiry"), ("holder", "Cardholder")] {
        if let Some(w) = wert(k) { werte.insert(rolle.into(), json!(w)); }
    }
    let pw = passwort(rows).filter(|_| !hosts.is_empty());
    let codes = otp.filter(|_| !hosts.is_empty()).map(|t| codes(t, jetzt, bis)).unwrap_or_default();
    let id = (passwort(rows).is_some() || otp.is_some()).then_some(id);
    if werte.is_empty() && id.is_none() { return None; }
    Some(json!({"titel": titel, "id": id, "bis": bis, "host": hosts.first().map_or("", String::as_str), "hosts": hosts, "domains": autofill::domains(&hosts), "werte": werte, "codes": codes, "passwort": pw}))
}

/// Zeilen für die Kopierseite: dieselben Felder wie in der Tastatur, dazu das Passwort an seiner Stelle.
fn zeilen(rows: &[DRow]) -> Vec<SchrittZeile> {
    rows.iter().enumerate().filter(|(_, r)| einsetzbar(r) || r.kind == "totp" || (r.key == "Password" && !r.copy.is_empty()))
        .map(|(i, r)| SchrittZeile { label: ss(&r.label), zeile: i as i32, fertig: false }).collect()
}

#[cfg(target_os = "ios")]
fn tastatur() -> bool { ios::schritt_da() }
/// Android: Cardfold-Tastatur in den Einstellungen des Handys eingeschaltet?
#[cfg(not(target_os = "ios"))]
fn tastatur() -> bool { with_activity(|env, act| env.call_method(act, "keyboardOn", "()Z", &[])?.z()).unwrap_or(false) }

/// Auf Android nimmt auch ein Passwortfeld die Cardfold-Tastatur an.
const MIT_PASSWORT: bool = !cfg!(target_os = "ios");

/// Knopf im Eintrag: Mit Tastatur beim ersten Mal die Anleitung, sonst sofort.
fn fragen() {
    let neu = with_st(|s| !s.data_dir.join(ERKLAERT).exists()).unwrap_or(true);
    if tastatur() && neu { edit::ask(tr("stepTitle"), trf(if MIT_PASSWORT { "andStepHow" } else { "stepHowIos" }, &[("n", &(DAUER / 60).to_string())]), tr("stepStart"), false, edit::ConfirmAct::Schritt) } else { starten() }
}

/// Kopierseite öffnen; mit Tastatur zugleich die Felder freigeben und das Passwort in die Zwischenablage legen.
pub(crate) fn starten() {
    let Some((w, _uuid, rows, otp, daten)) = with_st(|s| { let d = s.detail.as_ref()?; Some((s.w(), d.uuid.clone(), d.rows.clone(), d.totp.clone(), s.data_dir.clone())) }).flatten() else { return };
    let z = zeilen(&rows);
    if z.is_empty() { flash(tr("stepNothing")); return; }
    w.set_schritt_zeilen(Rc::new(VecModel::from(z)).into());
    w.set_schritt_hinweis(ss(tr(match (tastatur(), MIT_PASSWORT) { (false, _) => "stepPageHint", (_, true) => "andStepPageHint", _ => "stepPageHintIos" })));
    w.set_schritt_open(true);
    if !tastatur() { return; }
    let Some(j) = freigabe(w.get_d_title().as_str(), &rows, otp.as_ref(), totp::now_secs(), totp::now_secs() + DAUER, MIT_PASSWORT) else { return };
    if !ablegen(&j.to_string()) { flash(tr("stepFailed")); return; }
    let _ = std::fs::write(daten.join(ERKLAERT), "");
    #[cfg(target_os = "ios")]
    if ios::safari_da() { if let Some(j) = safari(w.get_d_title().as_str(), &_uuid, &rows, otp.as_ref(), totp::now_secs()) { ios::safari_ablegen(&j.to_string()); } }
    let pw = passwort(&rows).filter(|_| !MIT_PASSWORT);
    if let Some(p) = pw { copy_to_clipboard(&tr("field_password"), p, DAUER as u32); }
    flash(tr(if pw.is_some() { "stepReadyPassword" } else { "stepReady" }));
}

/// Feld angetippt: kopieren wie in der Detailansicht (mit der eingestellten Löschzeit) und abhaken.
fn kopieren(i: usize) {
    let Some(w) = with_st(|s| s.w()) else { return };
    let m = w.get_schritt_zeilen();
    let Some(mut z) = m.row_data(i) else { return };
    d_copy(z.zeile as usize);
    z.fertig = true;
    m.set_row_data(i, z);
}

pub(crate) fn leeren(w: &AppWindow) {
    w.set_schritt_open(false);
    w.set_schritt_zeilen(Rc::new(VecModel::<SchrittZeile>::default()).into());
}

#[cfg(target_os = "ios")]
fn ablegen(datei: &str) -> bool { ios::schritt_ablegen(datei) }
#[cfg(not(target_os = "ios"))]
fn ablegen(json: &str) -> bool {
    with_activity(|env, act| { let j = env.new_string(json)?; env.call_method(act, "shareFields", "(Ljava/lang/String;)Z", &[JValue::Object(&j)])?.z() }).unwrap_or(false)
}

pub fn connect(w: &AppWindow) {
    // Ruft auf iPhone und iPad zugleich das Aufräumen einer alten Freigabe auf.
    let _ = tastatur();
    #[cfg(target_os = "ios")]
    let _ = ios::safari_da();
    w.set_schritt_da(true);
    w.on_d_schritt(fragen);
    w.on_schritt_kopieren(|i| kopieren(i as usize));
    w.on_schritt_close(|| { if let Some(w) = with_st(|s| s.w()) { leeren(&w); } });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zeile(key: &str, label: &str, copy: &str, kind: &str, secret: bool) -> DRow {
        DRow { key: key.into(), label: label.into(), copy: copy.into(), kind: kind.into(), secret, ..Default::default() }
    }

    #[test]
    fn nur_einsetzbare_felder() {
        let rows = [
            zeile("Card Number", "Kartennummer", "4111111111111111", "pan", true),
            zeile("CVV", "Prüfziffer", "123", "text", true),
            zeile("PIN", "PIN", "9876", "text", true),
            zeile("URL", "Webseite", "https://example.org", "url", false),
            zeile("KP2A_URL", "Weitere Adresse", "androidapp://net.example", "text", false),
            zeile("Linked Account", "Konto", "abcdef0123", "entry", false),
            zeile("Passkey", "Passkey", "example.org", "text", false),
            zeile("Cardholder", "Karteninhaber", " Erika Muster ", "text", false),
        ];
        let j = freigabe("Musterkarte", &rows, None, 1000, 1000 + DAUER, false).unwrap();
        let namen: Vec<&str> = j["felder"].as_array().unwrap().iter().map(|f| f["name"].as_str().unwrap()).collect();
        assert_eq!(namen, ["Kartennummer", "Prüfziffer", "Karteninhaber"]);
        assert_eq!(j["felder"][2]["wert"], "Erika Muster");
        assert_eq!((j["bis"].as_u64(), j["passwort"].as_bool()), (Some(1000 + DAUER), Some(false)));
        let text = j.to_string();
        for geheim in ["9876", "abcdef0123", "example.org"] { assert!(!text.contains(geheim), "{geheim} in der Datei"); }
    }

    /// Passwort und Geheimnis des Zwei-Faktor-Codes dürfen nie in der Datei stehen; die Codes reichen lückenlos bis zum Ablauf.
    #[test]
    fn passwort_und_geheimnis_bleiben_im_tresor() {
        let t = totp::Totp::new(b"12345678901234567890".to_vec());
        let rows = [zeile("UserName", "Benutzername", "erika", "text", false), zeile("Password", "Passwort", "Streng-Geheim-7", "text", true),
                    zeile(totp::KEY_OTP, "Einmalcode", totp::CODE_FIELD, "totp", false)];
        let jetzt = 1_111_111_109;
        let j = freigabe("Musterseite", &rows, Some(&t), jetzt, jetzt + DAUER, false).unwrap();
        let text = j.to_string();
        assert!(j["passwort"].as_bool().unwrap());
        for geheim in ["Streng-Geheim-7", "12345678901234567890", totp::base32_encode(b"12345678901234567890").as_str()] { assert!(!text.contains(geheim)); }
        let codes = j["felder"][1]["codes"].as_array().unwrap();
        assert!(codes[0]["ab"].as_u64().unwrap() <= jetzt && codes.last().unwrap()["bis"].as_u64().unwrap() >= jetzt + DAUER);
        for p in codes.windows(2) { assert_eq!(p[0]["bis"], p[1]["ab"]); }
        assert_eq!(codes[0]["wert"].as_str().unwrap(), t.code_at(jetzt));
        // Android: Das Passwort steht als eigenes Feld darin, das Geheimnis des Codes weiterhin nicht.
        let j = freigabe("Musterseite", &rows, Some(&t), jetzt, jetzt + DAUER, true).unwrap();
        assert_eq!(j["felder"][1]["wert"], "Streng-Geheim-7");
        assert!(!j.to_string().contains("12345678901234567890"));
    }

    #[test]
    fn safari_bekommt_das_passwort_nur_mit_adresse() {
        let t = totp::Totp::new(b"12345678901234567890".to_vec());
        let mut rows = vec![zeile("UserName", "Benutzername", "erika", "text", false), zeile("Password", "Passwort", "Streng-Geheim-7", "text", true),
                            zeile("PIN", "PIN", "9876", "text", true)];
        let j = safari("Seite", "u1", &rows, Some(&t), 1000).unwrap();
        assert!(j["passwort"].is_null() && j["codes"].as_array().unwrap().is_empty() && !j.to_string().contains("Streng-Geheim-7"));
        rows.push(zeile("URL", "Webseite", "https://www.Example.org:8443/anmelden", "url", false));
        let j = safari("Seite", "u1", &rows, Some(&t), 1000).unwrap();
        assert_eq!((j["host"].as_str(), j["passwort"].as_str(), j["werte"]["user"].as_str()), (Some("example.org"), Some("Streng-Geheim-7"), Some("erika")));
        assert!(!j.to_string().contains("9876") && !j.to_string().contains("12345678901234567890"));
        // Adresse einer Android-App ist keine Webseite
        rows[3].copy = "androidapp://org.example".into();
        assert!(safari("App", "u1", &rows, None, 1000).unwrap()["passwort"].is_null());
        rows.push(zeile("KP2A_URL", "Weitere Adresse", "https://konto.example.net", "url", false));
        let j = safari("App", "u1", &rows, None, 1000).unwrap();
        assert_eq!((&j["host"], &j["hosts"], j["passwort"].is_null()), (&json!("konto.example.net"), &json!(["konto.example.net"]), false));
        assert_eq!((&j["domains"], &j["id"]), (&json!(["example.net"]), &json!("u1")));
        let karte = [zeile("Card Number", "Kartennummer", "4111 1111 1111 1111", "pan", true), zeile("Expiry", "Gültig bis", "08/2029", "text", false)];
        let k = safari("Karte", "u1", &karte, None, 0).unwrap();
        assert_eq!((&k["werte"]["exp"], k["id"].is_null()), (&json!("08/2029"), true));
        let kunde = [zeile("Customer Number", "Kundennummer", " 123 456 ", "text", false)];
        assert_eq!(safari("Laden", "u1", &kunde, None, 0).unwrap()["werte"]["member"], "123 456");
        assert!(safari("Leer", "u1", &[zeile("PIN", "PIN", "1", "text", true)], None, 0).is_none());
    }

    #[test]
    fn ohne_felder_keine_freigabe() {
        assert!(freigabe("Leer", &[zeile("PIN", "PIN", "1", "text", true)], None, 0, DAUER, true).is_none());
        assert!(freigabe("Nur Passwort", &[zeile("Password", "Passwort", "x", "text", true)], None, 0, DAUER, false).is_some());
    }
}
