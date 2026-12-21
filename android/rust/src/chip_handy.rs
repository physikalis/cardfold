//! Ausweis-Chip für einen gekoppelten PC lesen (der PC hat kein NFC). Protokoll: src/sync.rs, Abschnitt
//! „Ausweis-Chip“. Ablauf auf dem Handy:
//! 1. Anfrage kommt an (`Event::ChipGefragt`): bei geöffnetem Tresor Dialog „<PC> möchte einen Ausweis-Chip
//!    lesen“ mit Annehmen/Ablehnen; ohne geöffneten Tresor sofort Absage „gesperrt“.
//! 2. Annehmen: Chip wie im Editor lesen (ScanActivity, Modus „chip“) mit den übermittelten Zugangsdaten.
//! 3. Ergebnis (JSON wie `pass_chip::ergebnis_json`, JPEG 2000 schon hier in JPEG umgewandelt) verschlüsselt
//!    zurück; Abbruch in der ScanActivity bzw. Lesefehler als Absage.
//! Bricht der PC ab oder läuft die Frist ab (`Event::ChipEnde`), schließen Dialog bzw. ScanActivity.

use crate::*;
use crate::sync::{grund, ChipAbsage, ChipAnfrage, ChipAntwort};
use base64::Engine as _;

/// Offene Anfrage eines PCs: Kennung, Gerätename, Zugangsdaten; `liest` = ScanActivity läuft.
pub struct Fern { pub id: String, pub von: String, pub anfrage: ChipAnfrage, pub liest: bool }

fn antworten(id: &str, a: ChipAntwort) -> bool {
    with_st(|s| s.sync.engine.clone()).flatten().is_some_and(|e| e.chip_antworten(id, a))
}

fn absage(g: &str, text: &str) -> ChipAntwort { ChipAntwort::Absage(ChipAbsage::neu(g, text)) }

/// Eingehende Anfrage (Hauptfaden).
pub fn gefragt(von: String, anfrage: ChipAnfrage) {
    let offen = with_st(|s| s.vault.is_some()).unwrap_or(false);
    if !offen { antworten(&anfrage.id, absage(grund::GESPERRT, "")); return; }
    let Some(w) = with_st(|s| s.w()) else { return };
    w.set_chipreq_title(ss(tr("chipRemoteTitle")));
    w.set_chipreq_text(ss(trf("chipRemoteAsk", &[("name", &von)])));
    w.set_chipreq_tx_accept(ss(tr("chipRemoteAccept")));
    w.set_chipreq_tx_decline(ss(tr("chipRemoteDecline")));
    with_st(|s| s.sync.chip = Some(Fern { id: anfrage.id.clone(), von, anfrage, liest: false }));
    w.set_chipreq_open(true);
}

/// Annehmen bzw. Ablehnen im Dialog (auch Zurück-Taste = Ablehnen).
pub fn dialog_ergebnis(annehmen: bool) {
    let f = with_st(|s| { s.w().set_chipreq_open(false); s.sync.chip.take_if(|f| !f.liest) }).flatten();
    let Some(f) = f else { return };
    if !annehmen { antworten(&f.id, absage(grund::ABGELEHNT, "")); return; }
    match einlesen::nfc_zustand() {
        0 => { antworten(&f.id, absage(grund::FEHLER, &tr("nfcMissing"))); flash(tr("nfcMissing")); return; }
        1 => { antworten(&f.id, absage(grund::FEHLER, &tr("nfcOff"))); flash(tr("nfcOff")); return; }
        _ => {}
    }
    let Some(zugang) = f.anfrage.zugang() else { antworten(&f.id, absage(grund::CHIP, "chipErrAccess")); return };
    if !antworten(&f.id, ChipAntwort::Angenommen) { flash(trf("chipRemoteEnded", &[("name", &f.von)])); return; }
    if !einlesen::scan_start("chip", &tr("chipHint"), &tr("chipReading"), &zugang) {
        antworten(&f.id, absage(grund::FEHLER, &tr("cameraUnavailable")));
        flash(tr("cameraUnavailable"));
        return;
    }
    with_st(|s| s.sync.chip = Some(Fern { liest: true, ..f }));
}

/// Ergebnis der ScanActivity im Modus „chip“: `true`, wenn es zu einer Anfrage des PCs gehörte.
pub fn scan_ergebnis(text: Option<String>, fehler: Option<String>) -> bool {
    let Some(f) = with_st(|s| s.sync.chip.take_if(|f| f.liest)).flatten() else { return false };
    let antwort = match (text.filter(|t| !t.is_empty()), fehler.filter(|e| !e.is_empty())) {
        (Some(t), _) => antwort_aus_json(&t),
        (None, Some(e)) => absage(grund::FEHLER, &e),
        (None, None) => absage(grund::ABBRUCH, ""),
    };
    let meldung = match &antwort {
        ChipAntwort::Daten(_) => Some(trf("chipRemoteSent", &[("name", &f.von)])),
        ChipAntwort::Absage(a) if a.grund == grund::CHIP => Some(tr(&a.text)),
        ChipAntwort::Absage(a) if a.grund == grund::FEHLER => Some(a.text.clone()),
        _ => None,
    };
    let zugestellt = antworten(&f.id, antwort);
    if !zugestellt { flash(trf("chipRemoteEnded", &[("name", &f.von)])); }
    else if let Some(m) = meldung { flash(m); }
    true
}

/// JSON der ScanActivity als Antwort an den PC: Lesefehler als Absage (Übersetzungsschlüssel), Lichtbild im
/// Format JPEG 2000 schon hier in JPEG umgewandelt, damit der PC es ohne eigenen Decoder übernehmen kann.
pub fn antwort_aus_json(text: &str) -> ChipAntwort {
    let Ok(mut j) = serde_json::from_str::<serde_json::Value>(text) else { return absage(grund::CHIP, "chipErrData") };
    if let Some(k) = j.get("error").and_then(|e| e.as_str()) { return absage(grund::CHIP, k); }
    if j.get("art").and_then(|a| a.as_str()) == Some("jp2") {
        let roh = j.get("foto").and_then(|f| f.as_str()).and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok());
        if let Some((jpeg, _)) = roh.as_deref().and_then(einlesen::jp2_zu_jpeg) {
            j["foto"] = base64::engine::general_purpose::STANDARD.encode(jpeg).into();
            j["art"] = "jpeg".into();
        }
    }
    ChipAntwort::Daten(j.to_string())
}

/// Der PC hat abgebrochen oder die Frist ist abgelaufen: Dialog bzw. ScanActivity schließen.
pub fn ende(id: &str) {
    let Some(f) = with_st(|s| s.sync.chip.take_if(|f| f.id == id)).flatten() else { return };
    with_st(|s| s.w().set_chipreq_open(false));
    if f.liest { with_activity(|env, act| { env.call_method(act, "scanStop", "()V", &[])?; Ok(()) }); }
    flash(trf("chipRemoteEnded", &[("name", &f.von)]));
}

/// Beim Sperren: Dialog schließen; die Absage „gesperrt“ schickt der Netzdienst selbst (`Engine::clear`).
pub fn bei_sperre(s: &mut St) {
    if s.sync.chip.take().is_some() { s.w().set_chipreq_open(false); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn antwort_fuer_den_pc() {
        assert_eq!(antwort_aus_json(r#"{"error":"chipErrAccess","detail":"x"}"#), absage(grund::CHIP, "chipErrAccess"));
        assert_eq!(antwort_aus_json("kaputt"), absage(grund::CHIP, "chipErrData"));
        // JPEG 2000 wird JPEG (Musterbild aus den Testdaten)
        let pfad = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdaten/Lichtbild Muster.jp2");
        let jp2 = std::fs::read(pfad).unwrap();
        let j = serde_json::json!({"mrz": ["A"], "foto": base64::engine::general_purpose::STANDARD.encode(&jp2), "art": "jp2", "fotoFehler": ""});
        let ChipAntwort::Daten(d) = antwort_aus_json(&j.to_string()) else { panic!("keine Daten") };
        let v: serde_json::Value = serde_json::from_str(&d).unwrap();
        assert_eq!(v["art"], "jpeg");
        let jpeg = base64::engine::general_purpose::STANDARD.decode(v["foto"].as_str().unwrap()).unwrap();
        assert_eq!(&jpeg[..2], &[0xFF, 0xD8]);
        assert_eq!(v["mrz"][0], "A");
    }
}
