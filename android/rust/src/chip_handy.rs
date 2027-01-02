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
    // Erst merken, dann starten: iOS wählt die Kartensuche nach der angefragten Dokumentart.
    let id = f.id.clone();
    with_st(|s| s.sync.chip = Some(Fern { liest: true, ..f }));
    if !einlesen::scan_start("chip", &tr("chipHint"), &tr("chipReading"), &zugang) {
        with_st(|s| s.sync.chip = None);
        antworten(&id, absage(grund::FEHLER, &tr("cameraUnavailable")));
        flash(tr("cameraUnavailable"));
    }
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
    #[cfg(target_os = "ios")]
    if f.liest { crate::ios::chip_stop(); }
    #[cfg(not(target_os = "ios"))]
    if f.liest { with_activity(|env, act| { env.call_method(act, "scanStop", "()V", &[])?; Ok(()) }); }
    flash(trf("chipRemoteEnded", &[("name", &f.von)]));
}

/// Beim Sperren: Dialog schließen; die Absage „gesperrt“ schickt der Netzdienst selbst (`Engine::clear`).
pub fn bei_sperre(s: &mut St) {
    if s.sync.chip.take().is_some() { s.w().set_chipreq_open(false); }
    if let Some(f) = s.sync.chip_frage.take() {
        if let Some(e) = &s.sync.engine { e.chip_abbrechen(&f.id); }
        s.w().set_chipwait_open(false);
    }
}

// ---- Gegenrichtung: Gerät ohne NFC (iPad, iPhone ohne NFC-Berechtigung) bittet ein gekoppeltes Handy ----------

/// Laufende eigene Anfrage: Kennung und Eintrag des Editors.
pub struct Frage { pub id: String, pub uuid: String }

/// „Chip mit Handy lesen“ anbieten? Auf iPhone und iPad immer (ohne Handy nennt der Knopf den Weg zum Koppeln),
/// auf Android ohne NFC nur, wenn schon ein weiteres Handy gekoppelt ist.
pub fn fern_moeglich(s: &St) -> bool {
    cfg!(target_os = "ios") || s.vault.as_ref().is_some_and(|v| {
        let ich = v.sync_identity(&s.install_id).map(|m| m.device_id);
        v.sync_members().iter().any(|m| m.active() && m.kind == "phone" && Some(&m.id) != ich.as_ref())
    })
}

/// Anfrage an ein gekoppeltes Handy des Tresors schicken und den Wartedialog zeigen (wie `ed_chip_handy` am PC).
pub fn anfragen() {
    let vorher = with_st(|s| {
        let ed = s.ed.as_ref()?;
        let get = |k: &str| ed.work.get(k).map(String::from);
        let felder = crate::pass_chip::zugangsfelder(&get);
        if crate::pass_chip::zugang_text(&felder).is_none() { return Some(Err("chipPhoneNeedsAccess")); }
        let v = s.vault.as_ref()?;
        let (Some(ich), Some(g)) = (v.sync_identity(&s.install_id), v.sync_group()) else { return Some(Err("chipPhoneNone")) };
        if !v.sync_members().iter().any(|m| m.active() && m.kind == "phone" && m.id != ich.device_id) { return Some(Err("chipPhoneNone")); }
        Some(Ok((ed.work.uuid.clone(), g.sync_id, ChipAnfrage::neu(&ed.work.type_id, felder))))
    }).flatten();
    let (uuid, sid, anfrage) = match vorher { Some(Ok(x)) => x, Some(Err(k)) => { flash(tr(k)); return; } None => return };
    let Some(e) = sync_android::engine_oder_melden() else { return };
    sync_android::push(false);
    abbrechen();
    with_st(|s| {
        s.sync.chip_frage = Some(Frage { id: anfrage.id.clone(), uuid });
        let w = s.w();
        w.set_chipwait_text(ss(tr("chipPhoneWaiting")));
        w.set_chipwait_open(true);
    });
    e.chip_anfragen(&sid, anfrage);
}

/// Abbrechen im Wartedialog.
pub fn abbrechen() {
    with_st(|s| {
        if let (Some(f), Some(e)) = (s.sync.chip_frage.take(), s.sync.engine.as_ref()) { e.chip_abbrechen(&f.id); }
        s.w().set_chipwait_open(false);
    });
}

pub fn angenommen(id: &str, handy: &str) {
    with_st(|s| if s.sync.chip_frage.as_ref().is_some_and(|f| f.id == id) {
        s.w().set_chipwait_text(ss(trf("chipPhoneHold", &[("name", handy)])));
    });
}

/// Antwort des Handys: Daten wie nach eigenem Lesen in „Übernehmen“ zeigen, solange derselbe Eintrag offen ist.
pub fn ergebnis(id: &str, handy: &str, erg: Result<String, ChipAbsage>) {
    let Some(f) = with_st(|s| {
        let f = s.sync.chip_frage.take_if(|f| f.id == id)?;
        s.w().set_chipwait_open(false);
        Some(f)
    }).flatten() else { return };
    match erg {
        Ok(json) => if with_st(|s| s.ed.as_ref().is_some_and(|e| e.work.uuid == f.uuid)).unwrap_or(false) { einlesen::chip_json(&json) },
        Err(a) => flash(absage_text(handy, &a)),
    }
}

/// Absage in Worten (dieselbe Zuordnung wie `chip_absage_text` am PC).
fn absage_text(handy: &str, a: &ChipAbsage) -> String {
    match a.grund.as_str() {
        grund::ABGELEHNT => trf("chipPhoneDeclined", &[("name", handy)]),
        grund::GESPERRT => tr("chipPhoneLocked"),
        grund::ABBRUCH => tr("chipPhoneCancelled"),
        grund::ZEITLIMIT => tr("chipPhoneTimeout"),
        grund::CHIP if a.text.starts_with("chipErr") && crate::i18n::has(&a.text) => tr(&a.text),
        grund::CHIP => tr("chipErrData"),
        grund::KEIN_HANDY => tr("chipPhoneNone"),
        grund::NICHT_ERREICHBAR => tr("chipPhoneUnreachable"),
        grund::TRESOR_ZU => tr("chipPhoneVaultClosed"),
        grund::KEIN_LESER => tr("chipPhoneNoNfc"),
        grund::BESETZT => tr("chipPhoneBusy"),
        grund::VERSION | grund::VERALTET => tr("chipPhoneOld"),
        _ => trf("chipPhoneFailed", &[("error", &a.text)]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absagen_in_worten() {
        // Jeder Grund hat einen eigenen Text; Unbekanntes nennt den übermittelten Fehler.
        let alle = [grund::ABGELEHNT, grund::GESPERRT, grund::ABBRUCH, grund::ZEITLIMIT, grund::KEIN_HANDY, grund::NICHT_ERREICHBAR,
            grund::TRESOR_ZU, grund::KEIN_LESER, grund::BESETZT, grund::VERALTET];
        let texte: std::collections::HashSet<String> = alle.iter().map(|g| absage_text("Wiko", &ChipAbsage::neu(g, ""))).collect();
        assert_eq!(texte.len(), alle.len(), "{texte:?}");
        assert!(texte.iter().all(|t| !t.starts_with("chipPhone")), "Text fehlt: {texte:?}");
        assert_eq!(absage_text("Wiko", &ChipAbsage::neu(grund::CHIP, "chipErrAccess")), tr("chipErrAccess"));
        assert_eq!(absage_text("Wiko", &ChipAbsage::neu(grund::CHIP, "chipErrQuatsch")), tr("chipErrData"));
        assert!(absage_text("Wiko", &ChipAbsage::neu(grund::FEHLER, "kaputt")).contains("kaputt"));
    }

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
