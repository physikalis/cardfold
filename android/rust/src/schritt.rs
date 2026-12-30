//! „Schrittweise einfügen“: Angaben eines Eintrags nacheinander in eine andere App bringen.
//!
//! Überall gibt es dafür eine Seite mit einem Knopf je Feld; ein Tipp kopiert den Wert. Auf iPhone und iPad bekommt
//! zusätzlich die Cardfold-Tastatur den Eintrag für wenige Minuten.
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
    !berechnet && !matches!(r.kind.as_str(), "entry" | "url" | "totp") && !r.label.is_empty() && !r.copy.trim().is_empty()
        && (!r.secret || TROTZ_SCHUTZ.contains(&r.key.as_str()))
}

fn passwort(rows: &[DRow]) -> Option<&str> { rows.iter().find(|r| r.key == "Password" && !r.copy.is_empty()).map(|r| r.copy.as_str()) }

/// Inhalt der Datei für die Tastatur; None, wenn der Eintrag nichts zum Einsetzen hat. Vom Zwei-Faktor-Code stehen nur
/// die Codes bis zur Ablaufzeit darin, nie das Geheimnis, vom Passwort nur, dass es in der Zwischenablage liegt.
pub(crate) fn freigabe(titel: &str, rows: &[DRow], otp: Option<&totp::Totp>, jetzt: u64) -> Option<Value> {
    let bis = jetzt + DAUER;
    let mut felder: Vec<Value> = vec![];
    for r in rows {
        if einsetzbar(r) { felder.push(json!({"name": r.label, "wert": r.copy.trim()})); }
        if let (Some(t), "totp") = (otp, r.kind.as_str()) {
            let p = t.period.max(1);
            let codes: Vec<Value> = (jetzt / p..=(bis - 1) / p).map(|n| json!({"ab": n * p, "bis": (n + 1) * p, "wert": t.code_at(n * p)})).collect();
            felder.push(json!({"name": r.label, "codes": codes}));
        }
    }
    let pw = passwort(rows).is_some();
    if felder.is_empty() && !pw { return None; }
    Some(json!({"titel": titel, "bis": bis, "felder": felder, "passwort": pw}))
}

/// Zeilen für die Kopierseite: dieselben Felder wie in der Tastatur, dazu das Passwort an seiner Stelle.
fn zeilen(rows: &[DRow]) -> Vec<SchrittZeile> {
    rows.iter().enumerate().filter(|(_, r)| einsetzbar(r) || r.kind == "totp" || (r.key == "Password" && !r.copy.is_empty()))
        .map(|(i, r)| SchrittZeile { label: ss(&r.label), zeile: i as i32, fertig: false }).collect()
}

#[cfg(target_os = "ios")]
fn tastatur() -> bool { ios::schritt_da() }
#[cfg(not(target_os = "ios"))]
fn tastatur() -> bool { false }

/// Knopf im Eintrag: Mit Tastatur beim ersten Mal die Anleitung, sonst sofort.
fn fragen() {
    let neu = with_st(|s| !s.data_dir.join(ERKLAERT).exists()).unwrap_or(true);
    if tastatur() && neu { edit::ask(tr("stepTitle"), trf("stepHowIos", &[("n", &(DAUER / 60).to_string())]), tr("stepStart"), false, edit::ConfirmAct::Schritt) } else { starten() }
}

/// Kopierseite öffnen; mit Tastatur zugleich die Felder freigeben und das Passwort in die Zwischenablage legen.
pub(crate) fn starten() {
    let Some((w, rows, otp, daten)) = with_st(|s| { let d = s.detail.as_ref()?; Some((s.w(), d.rows.clone(), d.totp.clone(), s.data_dir.clone())) }).flatten() else { return };
    let z = zeilen(&rows);
    if z.is_empty() { flash(tr("stepNothing")); return; }
    w.set_schritt_zeilen(Rc::new(VecModel::from(z)).into());
    w.set_schritt_hinweis(ss(tr(if tastatur() { "stepPageHintIos" } else { "stepPageHint" })));
    w.set_schritt_open(true);
    if !tastatur() { return; }
    let Some(j) = freigabe(w.get_d_title().as_str(), &rows, otp.as_ref(), totp::now_secs()) else { return };
    if !ablegen(&j.to_string()) { flash(tr("stepFailed")); return; }
    let _ = std::fs::write(daten.join(ERKLAERT), "");
    let pw = passwort(&rows);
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
fn ablegen(_datei: &str) -> bool { false }

pub fn connect(w: &AppWindow) {
    // Ruft auf iPhone und iPad zugleich das Aufräumen einer alten Freigabe auf.
    let _ = tastatur();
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
            zeile("Linked Account", "Konto", "abcdef0123", "entry", false),
            zeile("Passkey", "Passkey", "example.org", "text", false),
            zeile("Cardholder", "Karteninhaber", " Erika Muster ", "text", false),
        ];
        let j = freigabe("Musterkarte", &rows, None, 1000).unwrap();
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
        let j = freigabe("Musterseite", &rows, Some(&t), jetzt).unwrap();
        let text = j.to_string();
        assert!(j["passwort"].as_bool().unwrap());
        for geheim in ["Streng-Geheim-7", "12345678901234567890", totp::base32_encode(b"12345678901234567890").as_str()] { assert!(!text.contains(geheim)); }
        let codes = j["felder"][1]["codes"].as_array().unwrap();
        assert!(codes[0]["ab"].as_u64().unwrap() <= jetzt && codes.last().unwrap()["bis"].as_u64().unwrap() >= jetzt + DAUER);
        for p in codes.windows(2) { assert_eq!(p[0]["bis"], p[1]["ab"]); }
        assert_eq!(codes[0]["wert"].as_str().unwrap(), t.code_at(jetzt));
    }

    #[test]
    fn ohne_felder_keine_freigabe() {
        assert!(freigabe("Leer", &[zeile("PIN", "PIN", "1", "text", true)], None, 0).is_none());
        assert!(freigabe("Nur Passwort", &[zeile("Password", "Passwort", "x", "text", true)], None, 0).is_some());
    }
}
