//! Ausweis-Chip am PC über das gekoppelte Handy lesen (der PC hat kein NFC).
//! Protokoll: sync.rs, Abschnitt „Ausweis-Chip“. Der PC schickt die Zugangsdaten aus dem Editor
//! (Dokumentnummer, Geburtsdatum, Ablaufdatum bzw. CAN), das Handy liest nach Bestätigung per NFC und schickt
//! das JSON des Chips zurück. Übernahme wie auf dem Handy: nur Felder, die der Kartentyp kennt, leere Werte
//! (z. B. Geschlecht „<“) überschreiben nichts, das Lichtbild wird als Anhang „foto.jpg“ vorgemerkt.

use super::*;
use crate::sync::{grund, ChipAbsage, ChipAnfrage};
use base64::Engine as _;

/// Laufende Anfrage am PC: Kennung, Tresor und Eintrag des Editors.
pub struct ChipLauf { pub id: String, pub vi: usize, pub uuid: String }

/// Ausgewertetes JSON des Chips: Editorfelder, Lichtbild (JPEG) und Hinweis zum Lichtbild (Schlüssel, Detail).
#[derive(Debug)]
pub struct ChipUebernahme { pub werte: Vec<(&'static str, String)>, pub foto: Option<Vec<u8>>, pub foto_hinweis: (&'static str, String) }

/// Name des Anhangs für das Lichtbild aus dem Chip (wie auf dem Handy).
pub const FOTO_ANHANG: &str = "foto.jpg";

/// JSON des Chips (`pass_chip::ergebnis_json`) auswerten; Fehler = Übersetzungsschlüssel.
pub fn chip_auswerten(json: &str, jahr: u32) -> Result<ChipUebernahme, &'static str> {
    let j: serde_json::Value = serde_json::from_str(json).map_err(|_| "chipErrData")?;
    if let Some(k) = j.get("error").and_then(|e| e.as_str()) {
        return Err(match k { "chipErrLink" => "chipErrLink", "chipErrNoPassport" => "chipErrNoPassport", "chipErrAccess" => "chipErrAccess", "chipErrSecure" => "chipErrSecure", _ => "chipErrData" });
    }
    let zeilen: Vec<String> = j.get("mrz").and_then(|m| m.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
    let format = mrz_lesen::format_von(&zeilen).ok_or("chipErrData")?;
    let refs: Vec<&str> = zeilen.iter().map(String::as_str).collect();
    let werte = mrz_lesen::mrz_werte(&mrz_lesen::felder(format, &refs), format, jahr);
    let roh = j.get("foto").and_then(|f| f.as_str()).and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok()).filter(|b| !b.is_empty());
    let (foto, foto_hinweis) = match (roh, j.get("art").and_then(|a| a.as_str()).unwrap_or("")) {
        (Some(b), "jpeg") if image::load_from_memory_with_format(&b, image::ImageFormat::Jpeg).is_ok() => (Some(b), ("chipPhotoSaved", String::new())),
        (Some(_), "jpeg") => (None, ("chipPhotoBroken", String::new())),
        // Das Handy wandelt JPEG 2000 vor dem Senden in JPEG um; gelang das nicht, kommt nur DG1 an.
        (Some(_), _) => (None, ("chipPhotoJp2", String::new())),
        (None, _) => (None, ("chipPhotoMissing", j.get("fotoFehler").and_then(|d| d.as_str()).unwrap_or("").to_string())),
    };
    Ok(ChipUebernahme { werte, foto, foto_hinweis })
}

fn jahr() -> u32 { use chrono::Datelike; chrono::Local::now().year() as u32 }

impl App {
    /// Knopf sichtbar? Dieselbe Bedingung wie „Chip lesen“ auf dem Handy.
    pub(crate) fn ed_chip_handy_moeglich(&self) -> bool {
        let Some(ed) = self.ed.as_ref() else { return false };
        pass_chip::chip_moeglich(&ed.work.type_id, ed.work.get("Document Type"))
    }

    /// „Chip mit Handy lesen“: Anfrage an ein gekoppeltes Handy des Tresors, Wartedialog zeigen.
    pub(crate) fn ed_chip_handy(&mut self) {
        if !self.ed_chip_handy_moeglich() { return; }
        let ed = self.ed.as_ref().unwrap();
        let (vi, uuid, typ) = (ed.vi, ed.work.uuid.clone(), ed.work.type_id.clone());
        let get = |k: &str| ed.work.get(k).map(String::from);
        let felder = pass_chip::zugangsfelder(&get);
        if pass_chip::zugang_text(&felder).is_none() { self.snack(self.t("chipPhoneNeedsAccess"), None); return; }
        let iid = self.st.install_id();
        let v = &self.vaults[vi].v;
        let (Some(me), Some(g)) = (v.sync_identity(&iid), v.sync_group()) else { self.snack(self.t("chipPhoneNone"), None); return };
        if !v.sync_members().iter().any(|m| m.active() && m.kind == "phone" && m.id != me.device_id) { self.snack(self.t("chipPhoneNone"), None); return; }
        let Some(e) = self.sync_engine() else { return };
        self.sync_push(false);
        if let Some(alt) = self.sync.chip.take() { e.chip_abbrechen(&alt.id); }
        let anfrage = ChipAnfrage::neu(&typ, felder);
        self.sync.chip = Some(ChipLauf { id: anfrage.id.clone(), vi, uuid });
        e.chip_anfragen(&g.sync_id, anfrage);
        let w = self.w();
        w.set_chip_wait_text(ss(self.t("chipPhoneWaiting")));
        w.set_chip_wait_open(true);
    }

    /// Abbrechen im Wartedialog (auch beim Sperren).
    pub(crate) fn chip_handy_abbrechen(&mut self) {
        if let (Some(l), Some(e)) = (self.sync.chip.take(), self.sync.engine.as_ref()) { e.chip_abbrechen(&l.id); }
        self.w().set_chip_wait_open(false);
    }

    pub(crate) fn chip_angenommen(&mut self, id: &str, handy: &str) {
        if self.sync.chip.as_ref().is_none_or(|l| l.id != id) { return; }
        self.w().set_chip_wait_text(ss(self.tf("chipPhoneHold", &[("name", handy)])));
    }

    pub(crate) fn chip_ergebnis(&mut self, id: &str, handy: &str, ergebnis: Result<String, ChipAbsage>) {
        let Some(lauf) = self.sync.chip.take_if(|l| l.id == id) else { return };
        self.w().set_chip_wait_open(false);
        match ergebnis {
            Ok(json) => self.chip_uebernehmen(&lauf, &json),
            Err(a) => { let t = self.chip_absage_text(handy, &a); self.snack(t, None); }
        }
    }

    fn chip_absage_text(&self, handy: &str, a: &ChipAbsage) -> String {
        match a.grund.as_str() {
            grund::ABGELEHNT => self.tf("chipPhoneDeclined", &[("name", handy)]),
            grund::GESPERRT => self.t("chipPhoneLocked"),
            grund::ABBRUCH => self.t("chipPhoneCancelled"),
            grund::ZEITLIMIT => self.t("chipPhoneTimeout"),
            grund::CHIP if a.text.starts_with("chipErr") && i18n::has(&a.text) => self.t(&a.text),
            grund::CHIP => self.t("chipErrData"),
            grund::KEIN_HANDY => self.t("chipPhoneNone"),
            grund::NICHT_ERREICHBAR => self.t("chipPhoneUnreachable"),
            grund::TRESOR_ZU => self.t("chipPhoneVaultClosed"),
            grund::KEIN_LESER => self.t("chipPhoneNoNfc"),
            grund::BESETZT => self.t("chipPhoneBusy"),
            grund::VERSION | grund::VERALTET => self.t("chipPhoneOld"),
            _ => self.tf("chipPhoneFailed", &[("error", &a.text)]),
        }
    }

    /// Felder und Lichtbild in den offenen Editor übernehmen (nur, wenn es noch derselbe Eintrag ist).
    fn chip_uebernehmen(&mut self, lauf: &ChipLauf, json: &str) {
        let u = match chip_auswerten(json, jahr()) { Ok(u) => u, Err(k) => { self.snack(self.t(k), None); return; } };
        if self.ed.as_ref().is_none_or(|e| e.vi != lauf.vi || e.work.uuid != lauf.uuid) { return; }
        let t = self.ed_type();
        let ed = self.ed.as_mut().unwrap();
        let mut n = 0;
        for (k, v) in &u.werte {
            if !t.fields.iter().chain(ed.custom.iter()).any(|f| f.key == *k) { continue; }
            ed.work.set(k, v);
            ed.from_qr.remove(*k);
            ed.from_mrz.remove(*k);
            ed.from_chip.insert(k.to_string());
            n += 1;
        }
        if let Some(f) = u.foto {
            ed.pending.retain(|(name, _)| !name.to_lowercase().starts_with("foto"));
            ed.pending.push((FOTO_ANHANG.to_string(), f));
        }
        ed.dirty = true;
        self.ed_rebuild(true);
        self.ed_preview();
        self.ed_mrz();
        let mut hinweis = self.tf(u.foto_hinweis.0, &[("detail", &u.foto_hinweis.1)]);
        if self.ed.as_ref().is_some_and(|e| e.work.type_id == "identity_card" && e.work.get("Address").is_none()) {
            hinweis = format!("{hinweis} {}", self.t("chipAddressHint"));
        }
        self.snack(format!("{} {hinweis}", self.tf("chipTaken", &[("n", &n.to_string())])), None);
    }
}

#[cfg(test)]
mod tests {
    //! Ganzer Weg mit der Chip-Simulation: PC fragt, „Handy“ liest den simulierten Musterpass (BSI-Muster
    //! ERIKA MUSTERMANN) mit den übermittelten Zugangsdaten und antwortet, der PC wertet das JSON aus.
    use super::*;
    use crate::pass_chip::simulation::ChipSim;
    use crate::sync::chip_tests::{ergebnis, muster_anfrage, paar, warte};
    use crate::sync::{ChipAntwort, Event};

    const MUSTER: [&str; 2] = ["P<D<<MUSTERMANN<<ERIKA<<<<<<<<<<<<<<<<<<<<<<", "C01X00T478D<<6408125F2702283<<<<<<<<<<<<<<<4"];

    fn muster_jpeg() -> Vec<u8> {
        let mut bild = image::GrayImage::new(60, 80);
        for (x, y, p) in bild.enumerate_pixels_mut() { p.0 = [((x * 3 + y * 2) % 256) as u8]; }
        let mut v = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageLuma8(bild).write_to(&mut v, image::ImageFormat::Jpeg).unwrap();
        v.into_inner()
    }

    #[test]
    fn chip_ueber_handy_mit_simulation() {
        let p = paar(true);
        let a = muster_anfrage();
        p.pc.chip_anfragen(&p.sid, a.clone());
        let erhalten = warte(&p.ev_handy, 10, |e| if let Event::ChipGefragt { anfrage, .. } = e { Some(anfrage) } else { None }).expect("keine Anfrage");
        p.handy.chip_antworten(&erhalten.id, ChipAntwort::Angenommen);
        let jpeg = muster_jpeg();
        let mut chip = ChipSim::neu("C01X00T47", "640812", "270228", ChipSim::musterpass(&MUSTER, &jpeg));
        chip.pace = Some(13);
        let json = pass_chip::ergebnis_json(pass_chip::lies_zugang(&mut chip, &erhalten.zugang().unwrap()));
        p.handy.chip_antworten(&erhalten.id, ChipAntwort::Daten(json));
        let r = ergebnis(&p.ev_pc, 10).expect("kein Ergebnis").expect("Absage");
        let u = chip_auswerten(&r, 2026).unwrap();
        let wert = |k: &str| u.werte.iter().find(|(x, _)| *x == k).map(|(_, v)| v.as_str());
        assert_eq!(wert("Surname"), Some("MUSTERMANN"));
        assert_eq!(wert("Given Names"), Some("ERIKA"));
        assert_eq!(wert("Document Number"), Some("C01X00T47"));
        assert_eq!(wert("Date of Birth"), Some("12.08.1964"));
        assert_eq!(wert("Expiry Date"), Some("28.02.2027"));
        assert_eq!(wert("Sex"), Some("W"));
        assert_eq!(u.foto.as_deref(), Some(&jpeg[..]));
        assert_eq!(u.foto_hinweis.0, "chipPhotoSaved");
    }

    #[test]
    fn auswerten_fehler_und_ohne_geschlecht() {
        assert_eq!(chip_auswerten(r#"{"error":"chipErrAccess","detail":"x"}"#, 2026).unwrap_err(), "chipErrAccess");
        assert_eq!(chip_auswerten(r#"{"error":"<script>","detail":"x"}"#, 2026).unwrap_err(), "chipErrData");
        assert_eq!(chip_auswerten("kaputt", 2026).unwrap_err(), "chipErrData");
        // Prüfziffer falsch
        assert_eq!(chip_auswerten(r#"{"mrz":["P<D<<MUSTERMANN<<ERIKA<<<<<<<<<<<<<<<<<<<<<<","C01X00T479D<<6408125F2702283<<<<<<<<<<<<<<<4"]}"#, 2026).unwrap_err(), "chipErrData");
        // Personalausweis (TD1) ohne Geschlecht „<“: kein Feld „Sex“, ohne Foto mit Grund
        let j = serde_json::json!({"mrz": ["IDD<<T220001293<<<<<<<<<<<<<<<", "6408125<2010315D<<<<<<<<<<<<<4", "MUSTERMANN<<ERIKA<<<<<<<<<<<<<"], "foto": "", "art": "", "fotoFehler": "DG2 ohne Bild"});
        let u = chip_auswerten(&j.to_string(), 2026).unwrap();
        assert!(u.werte.iter().all(|(k, _)| *k != "Sex"), "{:?}", u.werte);
        assert!(u.foto.is_none());
        assert_eq!(u.foto_hinweis, ("chipPhotoMissing", "DG2 ohne Bild".to_string()));
    }
}
