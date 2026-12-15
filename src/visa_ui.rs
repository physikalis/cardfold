//! Reisepass: eingetragene Visa als Tabelle (Land, Art, Gültig, Seite/Foto, Einreisen) in den Details und im
//! Bearbeiten (14.6), dazu das gespeicherte Foto der Datenseite bzw. Visumseite als Bild mit Vergrößerung (14.17).
//! Visa sind eigene Einträge vom Typ „Visum“; zum Pass gehören sie über die Passnummer.

use super::*;

thread_local! {
    /// Visa der zuletzt gezeigten Tabelle: (Tresor, Eintrag) je Zeile.
    static VISA: RefCell<Vec<(usize, String)>> = const { RefCell::new(Vec::new()) };
    /// Zuletzt geladenes Seitenfoto: (Eintrag, Anhang, Bild), damit nicht jede Aktualisierung neu dekodiert.
    static FOTO: RefCell<Option<(String, String, Image)>> = const { RefCell::new(None) };
}

/// Anhang mit dem Foto der Datenseite (beim Visum: der Visumseite).
pub(crate) fn seitenfoto(e: &Entry) -> Option<String> {
    e.attachments.iter().find(|n| {
        let l = n.to_lowercase();
        l.starts_with("datenseite") && (l.ends_with(".jpg") || l.ends_with(".jpeg") || l.ends_with(".png"))
    }).cloned()
}

/// Bild aus PNG/JPEG-Bytes, höchstens `max` Pixel an der längeren Seite.
pub(crate) fn bild(bytes: &[u8], max: u32) -> Option<Image> {
    let b = image::load_from_memory(bytes).ok()?;
    let b = if b.width().max(b.height()) > max { b.resize(max, max, image::imageops::FilterType::Triangle) } else { b };
    let rgba = b.to_rgba8();
    let buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(rgba.as_raw(), rgba.width(), rgba.height());
    Some(Image::from_rgba8(buf))
}

impl App {
    /// Visa zu einer Passnummer, die mit dem spätesten Ablauf zuerst.
    fn visa_von(&self, vi: usize, passnummer: &str) -> Vec<Entry> {
        let no = passnummer.replace(' ', "");
        if no.is_empty() || vi >= self.vaults.len() { return vec![]; }
        let mut v: Vec<Entry> = self.vaults[vi].live.iter()
            .filter(|x| !x.in_trash && x.type_id == "visa" && x.get("Passport Number").map(|p| p.replace(' ', "")) == Some(no.clone()))
            .cloned().collect();
        let ablauf = |e: &Entry| e.get("Expiry Date").and_then(|d| normalize_date(d, "Expiry Date"))
            .and_then(|n| chrono::NaiveDate::parse_from_str(&n, "%d.%m.%Y").ok());
        v.sort_by(|a, b| ablauf(b).cmp(&ablauf(a)));
        v
    }

    /// Zeilen der Visa-Tabelle zu einer Passnummer; die Einträge werden für Klicks gemerkt.
    pub(crate) fn visa_zeilen(&self, vi: usize, passnummer: &str) -> Vec<VisaRow> {
        let liste = self.visa_von(vi, passnummer);
        VISA.with(|v| *v.borrow_mut() = liste.iter().map(|e| (vi, e.uuid.clone())).collect());
        let arch = self.archive_set(vi);
        liste.iter().map(|x| {
            let datum = |k: &str| x.get(k).map(str::trim).filter(|d| !d.is_empty()).map(|d| normalize_date(d, k).unwrap_or_else(|| d.to_string())).unwrap_or_default();
            let von = { let v = datum("Valid From"); if v.is_empty() { datum("Issue Date") } else { v } };
            let bis = datum("Expiry Date");
            let abgelaufen = chrono::NaiveDate::parse_from_str(&bis, "%d.%m.%Y").is_ok_and(|d| d < today());
            let mut gueltig = match (von.is_empty(), bis.is_empty()) {
                (false, false) => format!("{von} – {bis}"),
                (true, false) => self.tf("visaUntil", &[("date", &bis)]),
                (false, true) => format!("{von} –"),
                _ => String::new(),
            };
            if abgelaufen { gueltig = format!("{gueltig} ({})", self.t("visaExpired")); }
            let seite = x.get("Passport Page").map(str::trim).filter(|s| !s.is_empty())
                .map(|s| if s.chars().all(|c| c.is_ascii_digit()) { self.tf("visaPage", &[("n", s)]) } else { s.to_string() }).unwrap_or_default();
            let einreisen = x.get("Entries").filter(|v| !v.is_empty()).map(|v| self.t_or(&format!("entries_{v}"), v)).unwrap_or_default();
            VisaRow {
                land: ss(x.get("Issuing State").unwrap_or("").trim()), art: ss(x.get("Visa Type").unwrap_or("").trim()), gueltig: ss(gueltig),
                seite: ss(seite), foto: seitenfoto(x).is_some(), einreisen: ss(einreisen), abgelaufen,
                warn: ss(if abgelaufen { String::new() } else { self.entry_badge(vi, x, &arch).0 }),
            }
        }).collect()
    }

    /// Seitenfoto eines Eintrags als Bild (zwischengespeichert).
    fn seitenfoto_bild(&self, vi: usize, e: &Entry) -> Option<Image> {
        let name = seitenfoto(e)?;
        if let Some(img) = FOTO.with(|f| f.borrow().as_ref().filter(|(u, n, _)| *u == e.uuid && *n == name).map(|(_, _, i)| i.clone())) { return Some(img); }
        let bytes = self.vaults.get(vi)?.v.attachment(&e.uuid, &name)?;
        let img = bild(&bytes, 2000)?;
        FOTO.with(|f| *f.borrow_mut() = Some((e.uuid.clone(), name, img.clone())));
        Some(img)
    }

    /// Details: Visa-Tabelle (Reisepass) und „Gespeichertes Foto der Datenseite“ bzw. „… der Visumseite“.
    pub(crate) fn d_visa_und_foto(&self, vi: usize, e: &Entry, t: &CardType) {
        let w = self.w();
        let pass = t.id == "passport" || e.get("Document Type") == Some("passport");
        let rows = if pass { self.visa_zeilen(vi, e.get("Document Number").unwrap_or("")) } else { vec![] };
        w.set_d_visas(model(rows));
        let doc = matches!(t.id.as_str(), "passport" | "identity_card" | "visa");
        match self.seitenfoto_bild(vi, e).filter(|_| doc) {
            Some(img) => {
                w.set_d_page_photo(img);
                w.set_d_page_photo_label(ss(self.t(if t.id == "visa" { "visaPagePhotoSaved" } else { "docPagePhotoSaved" })));
            }
            None => w.set_d_page_photo_label(ss("")),
        }
    }

    /// Bild groß zeigen (Klick oder Esc schließt).
    fn foto_zeigen(&self, img: Image, titel: String) {
        let w = self.w();
        w.set_photo_img(img);
        w.set_photo_title(ss(titel));
        w.set_photo_open(true);
    }

    /// Aktionen der Details: „page-photo“, „visa-open:i“, „visa-photo:i“. true = erledigt.
    pub(crate) fn d_visa_act(&mut self, what: &str) -> bool {
        let Some((vi, e)) = self.selected_entry() else { return false };
        if what == "page-photo" {
            let t = self.vaults[vi].type_of(&e.type_id);
            if let Some(img) = self.seitenfoto_bild(vi, &e) {
                let label = self.t(if t.id == "visa" { "visaPagePhotoSaved" } else { "docPagePhotoSaved" });
                let titel = if e.title.trim().is_empty() { label } else { format!("{} · {label}", e.title) };
                self.foto_zeigen(img, titel);
            }
            return true;
        }
        if let Some(i) = what.strip_prefix("visa-open:").and_then(|i| i.parse::<usize>().ok()) {
            if let Some((v, u)) = VISA.with(|l| l.borrow().get(i).cloned()) { self.tile_clicked(&format!("{v}::{u}")); }
            return true;
        }
        if let Some(i) = what.strip_prefix("visa-photo:").and_then(|i| i.parse::<usize>().ok()) {
            let Some((v, u)) = VISA.with(|l| l.borrow().get(i).cloned()) else { return true };
            let Some(x) = self.vaults.get(v).and_then(|o| o.entry(&u)).cloned() else { return true };
            if let Some(img) = self.seitenfoto_bild(v, &x) {
                let titel = format!("{} · {}", if x.title.trim().is_empty() { self.t("type_visa") } else { x.title.clone() }, self.t("visaPagePhotoSaved"));
                self.foto_zeigen(img, titel);
            }
            return true;
        }
        false
    }

    /// Bearbeiten: Visa-Tabelle des Passes (Passnummer wie gerade eingetragen).
    pub(crate) fn ed_visa_zeilen(&self) {
        let Some(ed) = self.ed.as_ref() else { return };
        let t = self.ed_type();
        let pass = t.id == "passport" || ed.work.get("Document Type") == Some("passport");
        let w = self.w();
        w.set_ed_visa_show(pass);
        w.set_ed_visas(model(if pass { self.visa_zeilen(ed.vi, ed.work.get("Document Number").unwrap_or("")) } else { vec![] }));
    }

    /// Bearbeiten: „add“ (Visum eintragen), „open:i“ (Visum öffnen), „photo:i“ (Foto der Visumseite anhängen).
    /// Eintragen und Öffnen speichern zuerst den Pass, damit nichts verloren geht.
    pub(crate) fn ed_visa(&mut self, k: &str) {
        let Some(ed) = self.ed.as_ref() else { return };
        let (vi, nr, folder) = (ed.vi, ed.work.get("Document Number").unwrap_or("").trim().to_string(), ed.work.folder.clone());
        if k == "add" {
            if nr.is_empty() { self.snack(self.t("visaNeedsNumber"), None); return; }
            self.ed_save();
            if self.ed.is_some() { return; }
            let mut work = self.vaults[vi].v.new_entry("visa");
            work.set("Passport Number", &nr);
            work.folder = folder;
            self.open_editor(vi, work, true);
            return;
        }
        let Some(i) = k.split_once(':').and_then(|(_, i)| i.parse::<usize>().ok()) else { return };
        let Some((v, u)) = VISA.with(|l| l.borrow().get(i).cloned()) else { return };
        if k.starts_with("open:") {
            self.ed_save();
            if self.ed.is_some() { return; }
            self.tile_clicked(&format!("{v}::{u}"));
        } else if k.starts_with("photo:") {
            let Some(p) = rfd::FileDialog::new().set_title(self.t("visaPagePhoto")).add_filter(self.t("wlImages"), &["png", "jpg", "jpeg"]).pick_file() else { return };
            let Ok(bytes) = std::fs::read(&p) else { return };
            let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_else(|| "jpg".into());
            let Some(x) = self.vaults.get(v).and_then(|o| o.entry(&u)).cloned() else { return };
            let mut r = Ok(());
            for alt in x.attachments.iter().filter(|n| n.to_lowercase().starts_with("datenseite")) {
                if r.is_ok() { r = self.vaults[v].v.remove_attachment(&u, alt); }
            }
            let name = format!("datenseite.{ext}");
            if r.is_ok() { r = self.vaults[v].v.add_attachment(&u, &name, bytes); }
            if let Some(o) = self.vaults.get_mut(v) { o.refresh(); }
            match r {
                Ok(()) => self.snack(self.tf("imageAttached", &[("name", &name)]), None),
                Err(e) => self.snack(self.tf("saveFailed", &[("error", &e.to_string())]), None),
            }
            self.ed_visa_zeilen();
        }
    }
}
