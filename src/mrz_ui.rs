//! Bearbeiten von Ausweisen und Pässen: maschinenlesbare Zone aus einem Foto der Datenseite lesen
//! (eigene Erkennung in `mrz_lesen`, offline). Felder werden nur übernommen, wenn alle Prüfziffern stimmen.

use super::*;

/// Ländercode der MRZ (ICAO, „D“ für Deutschland) ohne Füllzeichen; so erkennen ihn auch die Vorlagen.
fn staat(code: &str) -> String { code.trim_matches('<').trim().to_string() }

impl App {
    pub(crate) fn ed_mrz_foto(&mut self) {
        let Some(p) = rfd::FileDialog::new().set_title(self.t("mrzFromPhoto")).add_filter(self.t("wlImages"), &["png", "jpg", "jpeg"]).pick_file() else { return };
        let bild = match image::ImageReader::open(&p).and_then(|r| r.with_guessed_format()).map_err(|e| e.to_string()).and_then(|r| r.decode().map_err(|e| e.to_string())) {
            Ok(b) => b.to_luma8(),
            Err(_) => { self.snack(self.t("imageUnreadable"), None); return; }
        };
        let (b, h) = bild.dimensions();
        let Some(tr) = mrz_lesen::lies_bild(bild.as_raw(), b, h, b) else { self.snack(self.t("mrzNotFound"), None); return };
        let jahr = chrono_jahr();
        let f = &tr.felder;
        let Some(ed) = self.ed.as_mut() else { return };
        let vorher = ed.work.values.clone();
        let setze = |e: &mut Entry, k: &str, v: &str| { if !v.trim().is_empty() { e.set(k, v.trim()); } };
        setze(&mut ed.work, "Document Number", &f.nummer);
        setze(&mut ed.work, "Surname", &f.name);
        setze(&mut ed.work, "Given Names", &f.vornamen);
        setze(&mut ed.work, "Issuing State", &staat(&f.ausstellerstaat));
        setze(&mut ed.work, "Nationality", &staat(&f.staatsangehoerigkeit));
        setze(&mut ed.work, "MRZ Type", &f.dokumenttyp);
        if let Some(d) = mrz_lesen::datum_lesbar(&f.geburtsdatum, false, jahr) { ed.work.set("Date of Birth", &d); }
        if let Some(d) = mrz_lesen::datum_lesbar(&f.ablaufdatum, true, jahr) { ed.work.set("Expiry Date", &d); }
        // „<“ = keine Angabe (z. B. deutscher Personalausweis): nicht als „divers“ eintragen
        setze(&mut ed.work, "Sex", match f.geschlecht.as_str() { "F" => "W", "M" => "M", "X" => "X", _ => "" });
        if tr.format == mrz_lesen::MrzFormat::Td3 { setze(&mut ed.work, "Personal Number", &f.optionale_daten); }
        let neu: Vec<String> = ed.work.values.iter().filter(|(k, v)| vorher.get(*k) != Some(*v)).map(|(k, _)| k.clone()).collect();
        ed.from_mrz.extend(neu.iter().cloned());
        ed.from_qr.retain(|k| !neu.contains(k));
        ed.dirty = true;
        self.ed_rebuild(true);
        self.ed_preview();
        self.ed_mrz();
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        self.snack(self.tf("mrzRead", &[("n", &neu.len().to_string()), ("file", &name)]), None);
    }
}

fn chrono_jahr() -> u32 {
    let tage = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() / 86_400).unwrap_or(0);
    // Jahr aus Tagen seit 1970 (genügt für die Jahrhundertentscheidung bei Geburtsdaten)
    (1970 + (tage as f64 / 365.2425) as u64) as u32
}
