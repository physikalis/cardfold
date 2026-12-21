//! Übersicht „Vorlagen“ (14.25) und Designgenerator für Ausweisvorlagen (15.1–15.5).
//! Anzeige in ui/generator.slint (global `Dg`), Datenmodell und Zeichnen in vorlagen.rs.

use super::*;
use crate::vorlagen::{self, Kasten, Optionen, Vorlage};

/// Felder für die Auswahl „Feld“: Feldschlüssel und Übersetzungsschlüssel.
const FELDER: &[(&str, &str)] = &[
    ("Surname", "field_surname"), ("Given Names", "field_givenNames"), ("Full Name", "field_fullName"), ("Date of Birth", "field_dateOfBirth"), ("Sex", "field_sex"),
    ("Nationality", "field_nationality"), ("Place of Birth", "field_placeOfBirth"), ("Date and Place of Birth", "genFieldBirthPlace"),
    ("Document Number", "field_documentNumber"), ("MRZ Type", "field_mrzType"), ("Issue Date", "field_issueDate"), ("Expiry Date", "field_expiryDate"),
    ("Issuing Authority", "field_issuingAuthority"), ("Issuing Region", "field_issuingRegion"), ("Personal Number", "field_personalNumber"),
    ("CAN", "field_can"), ("Address", "field_address"), ("Height", "field_height"), ("Eye Color", "field_eyeColor"),
    ("License Classes", "field_licenseClasses"), ("Photo", "genFieldPhoto"), ("MRZ", "genFieldMrz"), ("State", "genFieldState"),
    ("Title", "genFieldTitle"), ("Code", "genFieldCode"), ("Badge", "genFieldBadge"), ("Signature", "genFieldSignature"), ("Text", "genFieldText"),
];

/// Seitenformat zum MRZ-Format (ICAO 9303): TD3 = Passdatenseite, TD2 = ID-2, TD1 = ID-1.
fn format_fuer(mrz: &str) -> Option<(f64, f64)> {
    match mrz { "TD3" => Some((125.0, 88.0)), "TD2" => Some((105.0, 74.0)), "TD1" => Some((doks::CARD_W, doks::CARD_H)), _ => None }
}

/// Zustand des offenen Designgenerators.
struct Gen { t: Vorlage, hinten: bool, sel: Option<usize>, dirty: bool }

thread_local! {
    static GEN: RefCell<Option<Gen>> = const { RefCell::new(None) };
    /// Reihenfolge der Kacheln in der Übersicht (ids).
    static LISTE: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// Gerasterte Kacheln (Vorlage als JSON + Größe → Bild): bei über 180 Vorlagen nur Geändertes neu zeichnen.
    static KACHELN: RefCell<HashMap<String, Image>> = RefCell::new(HashMap::new());
}

fn mit_gen<R>(f: impl FnOnce(&mut Gen) -> R) -> Option<R> { GEN.with(|g| g.borrow_mut().as_mut().map(f)) }

fn zahl(s: &str) -> Option<f64> { s.trim().trim_end_matches("mm").trim().replace(',', ".").parse::<f64>().ok().filter(|x| x.is_finite()) }
/// Anzeige in mm mit Komma, ohne überflüssige Nullen.
fn mm_text(x: f64) -> String {
    let s = format!("{:.2}", (x * 100.0).round() / 100.0);
    let s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    s.replace('.', ",")
}

/// Callbacks des globalen `Dg` anschließen.
pub(crate) fn wire(w: &AppWindow) {
    let g = w.global::<Dg>();
    g.on_open_template(|i| with_app(move |a| a.vorlage_oeffnen(i.max(0) as usize)));
    g.on_copy_template(|i| with_app(move |a| a.vorlage_kopieren(Some(i.max(0) as usize))));
    g.on_delete_template(|i| with_app(move |a| a.vorlage_loeschen(i.max(0) as usize)));
    g.on_new_template(|| with_app(|a| a.vorlage_kopieren(None)));
    g.on_select(|i| with_app(move |a| a.gen_select(i)));
    g.on_move_box(|i, x, y| with_app(move |a| a.gen_geometrie(i, Some((x as f64, y as f64)), None)));
    g.on_resize_box(|i, b, h| with_app(move |a| a.gen_geometrie(i, None, Some((b as f64, h as f64)))));
    g.on_prop(|k, v| with_app(move |a| a.gen_prop(&k, &v)));
    g.on_choose(|k, i| with_app(move |a| a.gen_choose(&k, i)));
    g.on_side_changed(|i| with_app(move |a| a.gen_seite(i == 1)));
    g.on_add_box(|| with_app(|a| a.gen_kasten_neu()));
    g.on_delete_box(|| with_app(|a| a.gen_kasten_weg()));
    g.on_save(|| with_app(|a| { a.gen_speichern(); }));
    g.on_close(|| with_app(|a| a.gen_schliessen(false)));
    g.on_close_answer(|k| with_app(move |a| a.gen_antwort(&k)));
}

impl App {
    fn feld_name(&self, key: &str) -> String {
        FELDER.iter().find(|f| f.0 == key).map(|f| self.t(f.1)).unwrap_or_else(|| key.to_string())
    }

    fn art_text(&self, k: doks::DocKind) -> String {
        self.t(match k { doks::DocKind::Passport => "genKindPassport", doks::DocKind::IdCard => "genKindId", doks::DocKind::Residence => "genKindResidence", doks::DocKind::Driving => "genKindDriving" })
    }

    fn mrz_text(&self, m: &str) -> String {
        match m { "TD1" => "TD1 (3 × 30)".into(), "TD2" => "TD2 (2 × 36)".into(), "TD3" => "TD3 (2 × 44)".into(), _ => self.t("genMrzNone") }
    }

    /// Länder für die Auswahl „Land“: EU, allgemein, dann alle Länder aus data/doc_templates/laender.json.
    fn gen_laender(&self) -> Vec<(String, String)> {
        let mut v = vec![("EU".to_string(), self.t("genCountryEu")), ("*".to_string(), self.t("genCountryAll"))];
        v.extend(doks::template_countries().into_iter().map(|(c, s)| (c.to_string(), format!("{c} · {s}"))));
        v
    }

    // ---- Übersicht ----------------------------------------------------------------------------

    /// Kacheln aller Vorlagen mit Musterdaten.
    pub(crate) fn vorlagen_refresh(&mut self) {
        let w = self.w();
        let sc = self.scale();
        let liste = vorlagen::alle();
        let (pw, ph) = ((230.0 * sc).round() as u32, (145.0 * sc).round() as u32);
        let tiles: Vec<DgTpl> = liste.iter().map(|t| {
            let schluessel = format!("{pw}x{ph}|{}", t.json_text());
            let img = KACHELN.with(|k| k.borrow().get(&schluessel).cloned()).unwrap_or_else(|| {
                let svg = doks::sample_svg(t, Optionen::default());
                let img = card::rasterize(&svg, pw, ph).map(Image::from_rgba8_premultiplied).unwrap_or_default();
                KACHELN.with(|k| k.borrow_mut().insert(schluessel, img.clone()));
                img
            });
            let mut sub = vec![self.art_text(t.art), self.mrz_text(&t.mrz), format!("{} × {} mm", mm_text(t.b), mm_text(t.h))];
            if t.hinten.is_some() { sub.push(self.t("tplFrontBack")); }
            if t.eigene { sub.push(self.t("tplCustom")); }
            if !t.aktiv { sub.push(self.t("tplInactive")); }
            DgTpl { name: ss(&t.name), sub: ss(sub.join(" · ")), img, custom: t.eigene }
        }).collect();
        LISTE.with(|l| *l.borrow_mut() = liste.iter().map(|t| t.id.clone()).collect());
        w.global::<Dg>().set_templates(model(tiles));
    }

    fn vorlage_nr(&self, i: usize) -> Option<Vorlage> {
        let id = LISTE.with(|l| l.borrow().get(i).cloned())?;
        vorlagen::alle().into_iter().find(|t| t.id == id)
    }

    fn vorlage_oeffnen(&mut self, i: usize) {
        if let Some(t) = self.vorlage_nr(i) { self.gen_oeffnen(t); }
    }

    /// Neue Vorlage als Kopie (ohne Nummer: Kopie der allgemeinen Ausweisvorlage).
    fn vorlage_kopieren(&mut self, i: Option<usize>) {
        let quelle = match i {
            Some(i) => self.vorlage_nr(i),
            None => vorlagen::alle().into_iter().find(|t| t.id == "allgemein-ausweis").or_else(|| vorlagen::alle().into_iter().next()),
        };
        let Some(q) = quelle else { return };
        let name = self.tf("tplCopyName", &[("name", &q.name)]);
        let k = vorlagen::kopie(&q, &name);
        self.gen_oeffnen(k);
        self.w().global::<Dg>().set_note(ss(self.t("tplCopyNote")));
    }

    fn vorlage_loeschen(&mut self, i: usize) {
        let Some(t) = self.vorlage_nr(i) else { return };
        if !t.eigene { return; }
        match vorlagen::loeschen(&t) {
            Ok(()) => { self.cache.clear(); self.snack(self.tf("tplDeleted", &[("name", &t.name)]), None); }
            Err(e) => self.snack(format!("{}: {e}", self.t("tplDelete")), None),
        }
        self.vorlagen_refresh();
    }

    // ---- Designgenerator ----------------------------------------------------------------------

    fn gen_oeffnen(&mut self, t: Vorlage) {
        // Eine neue, noch nie gespeicherte Kopie gilt als ungespeicherte Änderung.
        let dirty = t.eigene && t.pfad.is_none();
        GEN.with(|g| *g.borrow_mut() = Some(Gen { t, hinten: false, sel: None, dirty }));
        let w = self.w();
        let d = w.global::<Dg>();
        d.set_note(ss(""));
        d.set_note_error(false);
        d.set_ask_close(false);
        d.set_fields(smodel(FELDER.iter().map(|f| self.t(f.1)).collect()));
        d.set_fonts(smodel((0..vorlagen::SCHRIFTEN.len()).map(|i| self.t(&format!("genFont{i}"))).collect()));
        d.set_caps(smodel(vec![self.t("genCapsAlways"), self.t("genCapsAsTyped")]));
        d.set_countries(smodel(self.gen_laender().into_iter().map(|l| l.1).collect()));
        d.set_kinds(smodel(vorlagen::ARTEN.iter().map(|a| self.art_text(a.1)).collect()));
        d.set_mrz_formats(smodel(vorlagen::MRZ_FORMATE.iter().map(|m| self.mrz_text(m)).collect()));
        d.set_tiles(smodel(vec![self.t("genTileCover"), self.t("genTileCard")]));
        self.gen_alles();
        d.set_open(true);
    }

    /// Kopf, Vorlagen-Eigenschaften, Kästen und Vorschau neu setzen.
    fn gen_alles(&mut self) {
        let Some((t, hinten)) = mit_gen(|g| (g.t.clone(), g.hinten)) else { return };
        let w = self.w();
        let d = w.global::<Dg>();
        d.set_title(ss(format!("{}: {}", self.t("genTitle"), t.name)));
        d.set_t_name(ss(&t.name));
        let laender = self.gen_laender();
        let li = match laender.iter().position(|l| l.0 == t.land) {
            Some(i) => i,
            None => { let mut n: Vec<String> = laender.iter().map(|l| l.1.clone()).collect(); n.push(t.land.clone()); d.set_countries(smodel(n)); laender.len() }
        };
        d.set_t_country(li as i32);
        d.set_t_kind(vorlagen::ARTEN.iter().position(|a| a.1 == t.art).unwrap_or(1) as i32);
        d.set_t_mrz(vorlagen::MRZ_FORMATE.iter().position(|m| *m == t.mrz).unwrap_or(3) as i32);
        d.set_t_tile(if t.kachel == "umschlag" { 0 } else { 1 });
        d.set_t_active(t.aktiv);
        d.set_page_w(t.b as f32);
        d.set_page_h(t.h as f32);
        d.set_format_text(ss(format!("{} {} × {} mm", self.t("genFormat"), mm_text(t.b), mm_text(t.h))));
        d.set_has_back(t.hinten.is_some());
        d.set_side(if hinten && t.hinten.is_some() { 1 } else { 0 });
        let boxes: Vec<DgBox> = t.seite(hinten).kaesten.iter().map(|k| self.dg_box(k)).collect();
        d.set_boxes(model(boxes));
        self.gen_auswahl_zeigen();
        self.gen_vorschau();
    }

    fn dg_box(&self, k: &Kasten) -> DgBox {
        let kurz = k.beschriftung.split('/').next().unwrap_or("").trim().to_string();
        let label = if kurz.is_empty() || k.feld == "Text" { self.feld_name(&k.feld) } else { kurz };
        DgBox { label: ss(label), x: k.x as f32, y: k.y as f32, w: k.b as f32, h: k.h as f32 }
    }

    /// Live-Vorschau mit Musterdaten und Raster.
    fn gen_vorschau(&mut self) {
        let Some((t, hinten)) = mit_gen(|g| (g.t.clone(), g.hinten)) else { return };
        let svg = doks::sample_svg(&t, Optionen { hinten, diskret: false, ohne_rand: true, raster: true });
        let px = (1100.0 * self.scale().max(1.0)).round() as u32;
        let h = (px as f64 * t.h / t.b).round() as u32;
        let img = card::rasterize(&svg, px, h).map(Image::from_rgba8_premultiplied).unwrap_or_default();
        self.w().global::<Dg>().set_page(img);
    }

    /// Eigenschaften des gewählten Kastens in die Felder rechts.
    fn gen_auswahl_zeigen(&mut self) {
        let Some((k, sel)) = mit_gen(|g| (g.sel.and_then(|i| g.t.seite(g.hinten).kaesten.get(i).cloned()), g.sel)) else { return };
        let w = self.w();
        let d = w.global::<Dg>();
        d.set_sel(sel.map(|i| i as i32).unwrap_or(-1));
        let Some(k) = k else { d.set_sel_title(ss(self.t("genNoSelection"))); return };
        let name = { let b = self.dg_box(&k); b.label.to_string() };
        d.set_sel_title(ss(self.tf("genSelectedName", &[("name", &name)]).to_uppercase()));
        let fi = match FELDER.iter().position(|f| f.0 == k.feld) {
            Some(i) => i,
            None => { let mut n: Vec<String> = FELDER.iter().map(|f| self.t(f.1)).collect(); n.push(k.feld.clone()); d.set_fields(smodel(n)); FELDER.len() }
        };
        d.set_f_field(fi as i32);
        d.set_f_label(ss(&k.beschriftung));
        d.set_f_x(ss(mm_text(k.x)));
        d.set_f_y(ss(mm_text(k.y)));
        d.set_f_w(ss(mm_text(k.b)));
        d.set_f_h(ss(mm_text(k.h)));
        d.set_f_size(ss(mm_text(k.groesse)));
        d.set_f_font(vorlagen::SCHRIFTEN.iter().position(|s| s.0 == k.schrift).unwrap_or(0) as i32);
        d.set_f_caps(if k.gross { 0 } else { 1 });
    }

    /// Eine Zeile der Kastenliste nach einer Änderung (ohne das Modell zu ersetzen: ein Ziehen bleibt erhalten).
    fn gen_zeile(&mut self, i: usize) {
        let Some(k) = mit_gen(|g| g.t.seite(g.hinten).kaesten.get(i).cloned()).flatten() else { return };
        let b = self.dg_box(&k);
        let m = self.w().global::<Dg>().get_boxes();
        if i < m.row_count() { m.set_row_data(i, b); }
    }

    fn gen_select(&mut self, i: i32) {
        mit_gen(|g| g.sel = (i >= 0 && (i as usize) < g.t.seite(g.hinten).kaesten.len()).then_some(i as usize));
        self.gen_auswahl_zeigen();
    }

    /// Kasten verschieben bzw. Größe ändern; Ergebnis im Raster 2 mm und auf der Seite.
    fn gen_geometrie(&mut self, i: i32, lage: Option<(f64, f64)>, groesse: Option<(f64, f64)>) {
        if i < 0 { return; }
        let ok = mit_gen(|g| {
            let (pb, ph) = (g.t.b, g.t.h);
            let hinten = g.hinten;
            let Some(k) = g.t.seite_mut(hinten).kaesten.get_mut(i as usize) else { return false };
            if let Some((b, h)) = groesse {
                k.b = vorlagen::einrasten(b).clamp(vorlagen::RASTER, pb - k.x.max(0.0));
                k.h = vorlagen::einrasten(h).clamp(vorlagen::RASTER, ph - k.y.max(0.0));
            }
            if let Some((x, y)) = lage {
                k.x = vorlagen::einrasten(x).clamp(0.0, (pb - k.b).max(0.0));
                k.y = vorlagen::einrasten(y).clamp(0.0, (ph - k.h).max(0.0));
            }
            g.sel = Some(i as usize);
            g.dirty = true;
            true
        }).unwrap_or(false);
        if !ok { return; }
        self.gen_zeile(i as usize);
        self.gen_auswahl_zeigen();
        self.gen_vorschau();
    }

    /// Textfeld geändert (Beschriftung, Lage, Größe, Schriftgröße, Name der Vorlage). Ungültige Zahlen werden übergangen.
    fn gen_prop(&mut self, key: &str, v: &str) {
        let n = zahl(v);
        let geaendert = mit_gen(|g| {
            if key == "name" { g.t.name = v.trim().to_string(); g.dirty = true; return true; }
            let (pb, ph) = (g.t.b, g.t.h);
            let hinten = g.hinten;
            let Some(i) = g.sel else { return false };
            let Some(k) = g.t.seite_mut(hinten).kaesten.get_mut(i) else { return false };
            match (key, n) {
                ("label", _) => k.beschriftung = v.to_string(),
                ("x", Some(x)) => k.x = x.clamp(0.0, pb),
                ("y", Some(y)) => k.y = y.clamp(0.0, ph),
                ("w", Some(b)) if b > 0.0 => k.b = b.min(pb),
                ("h", Some(h)) if h > 0.0 => k.h = h.min(ph),
                ("size", Some(s)) if s > 0.0 => k.groesse = s.min(40.0),
                _ => return false,
            }
            g.dirty = true;
            true
        }).unwrap_or(false);
        if !geaendert { return; }
        if key == "name" {
            let t = mit_gen(|g| g.t.name.clone()).unwrap_or_default();
            self.w().global::<Dg>().set_title(ss(format!("{}: {}", self.t("genTitle"), t)));
            return;
        }
        if let Some(i) = mit_gen(|g| g.sel).flatten() { self.gen_zeile(i); }
        if key == "label" {
            let t = mit_gen(|g| g.sel.and_then(|i| g.t.seite(g.hinten).kaesten.get(i).cloned())).flatten();
            if let Some(k) = t { let b = self.dg_box(&k); self.w().global::<Dg>().set_sel_title(ss(self.tf("genSelectedName", &[("name", b.label.as_str())]).to_uppercase())); }
        }
        self.gen_vorschau();
    }

    /// Auswahlliste geändert.
    fn gen_choose(&mut self, key: &str, i: i32) {
        let i = i.max(0) as usize;
        let laender = self.gen_laender();
        let alles = mit_gen(|g| {
            let hinten = g.hinten;
            g.dirty = true;
            match key {
                "active" => { g.t.aktiv = i == 1; false }
                "country" => { if let Some(l) = laender.get(i) { g.t.land = l.0.clone(); } false }
                "kind" => {
                    let art = vorlagen::ARTEN.get(i).map(|a| a.1).unwrap_or(doks::DocKind::IdCard);
                    g.t.art = art;
                    let mrz = doks::default_mrz(art);
                    g.t.mrz = mrz.to_string();
                    if let Some((b, h)) = format_fuer(mrz) { g.t.b = b; g.t.h = h; }
                    g.t.kachel = if art == doks::DocKind::Passport { "umschlag".into() } else { "karte".into() };
                    if art != doks::DocKind::Passport && g.t.hinten.is_none() {
                        g.t.hinten = Some(vorlagen::Seite { muster: Some((30.0, 24.0)), kaesten: vec![] });
                    }
                    klemmen(&mut g.t);
                    true
                }
                "mrz" => {
                    let m = vorlagen::MRZ_FORMATE.get(i).copied().unwrap_or("keins");
                    g.t.mrz = m.to_string();
                    if let Some((b, h)) = format_fuer(m) { g.t.b = b; g.t.h = h; }
                    klemmen(&mut g.t);
                    true
                }
                "tile" => { g.t.kachel = vorlagen::KACHELN.get(i).copied().unwrap_or("karte").to_string(); false }
                _ => {
                    let Some(s) = g.sel else { return false };
                    let Some(k) = g.t.seite_mut(hinten).kaesten.get_mut(s) else { return false };
                    match key {
                        "field" => if let Some(f) = FELDER.get(i) {
                            k.feld = f.0.to_string();
                            k.art = match (f.0, k.art.as_str()) {
                                ("Photo", _) => "foto".into(),
                                ("MRZ", _) => "mrz".into(),
                                ("License Classes", a @ ("klassen" | "zeile")) => a.into(),
                                ("Badge", _) => "marke".into(),
                                ("Signature", _) => "beschriftung".into(),
                                (_, "foto" | "mrz" | "marke" | "klassen") => "feld".into(),
                                (_, a) => a.into(),
                            };
                        },
                        "font" => if let Some(s) = vorlagen::SCHRIFTEN.get(i) { k.schrift = s.0.to_string(); },
                        "caps" => k.gross = i == 0,
                        _ => {}
                    }
                    false
                }
            }
        });
        match alles {
            Some(true) => self.gen_alles(),
            Some(false) => {
                if let Some(s) = mit_gen(|g| g.sel).flatten() { self.gen_zeile(s); }
                self.gen_auswahl_zeigen();
                self.gen_vorschau();
            }
            None => {}
        }
    }

    fn gen_seite(&mut self, hinten: bool) {
        mit_gen(|g| { g.hinten = hinten && g.t.hinten.is_some(); g.sel = None; });
        self.gen_alles();
    }

    /// Neuer Kasten oben links im freien Raster.
    fn gen_kasten_neu(&mut self) {
        mit_gen(|g| {
            let hinten = g.hinten;
            let s = g.t.seite_mut(hinten);
            s.kaesten.push(Kasten::neu("Surname", 4.0, 4.0));
            g.sel = Some(s.kaesten.len() - 1);
            g.dirty = true;
        });
        self.gen_alles();
    }

    fn gen_kasten_weg(&mut self) {
        mit_gen(|g| {
            let hinten = g.hinten;
            if let Some(i) = g.sel.take() {
                let s = g.t.seite_mut(hinten);
                if i < s.kaesten.len() { s.kaesten.remove(i); g.dirty = true; }
            }
        });
        self.gen_alles();
    }

    /// „Vorlage speichern“: JSON in den Ordner der eigenen Vorlagen. true = gespeichert.
    fn gen_speichern(&mut self) -> bool {
        let Some(mut t) = mit_gen(|g| g.t.clone()) else { return false };
        if t.name.trim().is_empty() { t.name = self.t("tplUnnamed"); }
        let w = self.w();
        let d = w.global::<Dg>();
        match vorlagen::speichern(&mut t) {
            Ok(p) => {
                d.set_note(ss(self.tf("tplSaved", &[("path", &p.display().to_string())])));
                d.set_note_error(false);
                mit_gen(|g| { g.t = t; g.dirty = false; });
                self.cache.clear();
                self.vorlagen_refresh();
                true
            }
            Err(e) => { d.set_note(ss(format!("{}: {e}", self.t("tplSaveFailed")))); d.set_note_error(true); false }
        }
    }

    /// Antwort auf die Nachfrage beim Schließen.
    fn gen_antwort(&mut self, k: &str) {
        self.w().global::<Dg>().set_ask_close(false);
        match k {
            "discard" => self.gen_schliessen(true),
            "save" => { if self.gen_speichern() { self.gen_schliessen(true); } }
            _ => {}
        }
    }

    /// Schließen; mit ungespeicherten Änderungen erst nachfragen (außer `verwerfen`).
    fn gen_schliessen(&mut self, verwerfen: bool) {
        if !verwerfen && mit_gen(|g| g.dirty).unwrap_or(false) {
            self.w().global::<Dg>().set_ask_close(true);
            return;
        }
        GEN.with(|g| *g.borrow_mut() = None);
        self.w().global::<Dg>().set_open(false);
        self.vorlagen_refresh();
    }
}

/// Kästen nach einem Formatwechsel auf die Seite holen.
fn klemmen(t: &mut Vorlage) {
    let (pb, ph) = (t.b, t.h);
    let mut seiten = vec![&mut t.vorn];
    if let Some(h) = t.hinten.as_mut() { seiten.push(h); }
    for s in seiten {
        for k in &mut s.kaesten {
            k.b = k.b.min(pb);
            k.h = k.h.min(ph);
            k.x = k.x.clamp(0.0, pb - k.b);
            k.y = k.y.clamp(0.0, ph - k.h);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zahlen_lesen() {
        assert_eq!(zahl("12,5"), Some(12.5));
        assert_eq!(zahl(" 3 mm"), Some(3.0));
        assert_eq!(zahl("x"), None);
        assert_eq!(mm_text(10.2), "10,2");
        assert_eq!(mm_text(4.0), "4");
    }

    #[test]
    fn alle_felder_uebersetzt() {
        for (_, k) in FELDER { assert!(i18n::has(k), "Übersetzung fehlt: {k}"); }
        for i in 0..vorlagen::SCHRIFTEN.len() { assert!(i18n::has(&format!("genFont{i}"))); }
    }
}

/// Bedient Übersicht und Designgenerator unsichtbar im Speicher (kein Fenster) und legt PNG-Bilder ab.
/// PowerShell: `$env:CARDFOLD_PROBE = "<leerer Ordner>"; cargo test -j 2 --bin cardfold-rs -- --ignored generator_im_speicher`
#[cfg(test)]
mod im_speicher {
    use super::*;
    use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
    use slint::platform::{EventLoopProxy, Platform, PointerEventButton, WindowAdapter, WindowEvent};
    use std::sync::{Arc, Mutex};

    const BREIT: u32 = 1280;
    const HOCH: u32 = 820;
    type Auftraege = Arc<Mutex<Vec<Box<dyn FnOnce() + Send>>>>;

    struct Post(Auftraege);
    impl EventLoopProxy for Post {
        fn quit_event_loop(&self) -> Result<(), slint::EventLoopError> { Ok(()) }
        fn invoke_from_event_loop(&self, e: Box<dyn FnOnce() + Send>) -> Result<(), slint::EventLoopError> { self.0.lock().unwrap().push(e); Ok(()) }
    }

    struct Buehne { fenster: Rc<MinimalSoftwareWindow>, post: Auftraege, start: Instant, bilder: PathBuf }

    impl Platform for Buehne {
        fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> { Ok(self.fenster.clone()) }
        fn duration_since_start(&self) -> Duration { self.start.elapsed() }
        fn new_event_loop_proxy(&self) -> Option<Box<dyn EventLoopProxy>> { Some(Box::new(Post(self.post.clone()))) }
        fn run_event_loop(&self) -> Result<(), slint::PlatformError> { ablauf(self); Ok(()) }
    }

    impl Buehne {
        fn warten(&self) {
            for _ in 0..4 {
                std::thread::sleep(Duration::from_millis(100));
                let a: Vec<_> = self.post.lock().unwrap().drain(..).collect();
                for f in a { f(); }
                slint::platform::update_timers_and_animations();
                self.zeichnen();
            }
        }
        fn zeichnen(&self) -> Vec<slint::Rgb8Pixel> {
            let mut p = vec![slint::Rgb8Pixel::default(); (BREIT * HOCH) as usize];
            self.fenster.request_redraw();
            self.fenster.draw_if_needed(|r| { r.render(&mut p, BREIT as usize); });
            p
        }
        fn bild(&self, name: &str) {
            self.warten();
            let p = self.zeichnen();
            let mut pix = resvg::tiny_skia::Pixmap::new(BREIT, HOCH).unwrap();
            for (o, x) in pix.data_mut().chunks_mut(4).zip(p) { o.copy_from_slice(&[x.r, x.g, x.b, 255]); }
            std::fs::write(self.bilder.join(format!("{name}.png")), pix.encode_png().unwrap()).unwrap();
        }
        fn maus(&self, ev: WindowEvent) { self.fenster.dispatch_event(ev); slint::platform::update_timers_and_animations(); }
        /// Ziehen mit gedrückter linker Taste von a nach b (in Schritten).
        fn ziehen(&self, a: (f32, f32), b: (f32, f32)) {
            let pos = |x: f32, y: f32| slint::LogicalPosition::new(x, y);
            self.maus(WindowEvent::PointerMoved { position: pos(a.0, a.1) });
            self.maus(WindowEvent::PointerPressed { position: pos(a.0, a.1), button: PointerEventButton::Left });
            for s in 1..=8 {
                let f = s as f32 / 8.0;
                self.maus(WindowEvent::PointerMoved { position: pos(a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f) });
            }
            self.maus(WindowEvent::PointerReleased { position: pos(b.0, b.1), button: PointerEventButton::Left });
            self.warten();
        }
    }

    fn app<R>(f: impl FnOnce(&mut App) -> R) -> R {
        let s = APP.with(|a| a.borrow().as_ref().and_then(Weak::upgrade)).expect("App läuft");
        let mut a = s.borrow_mut();
        f(&mut a)
    }

    fn kasten(i: usize) -> Kasten { mit_gen(|g| g.t.seite(g.hinten).kaesten[i].clone()).unwrap() }

    fn ablauf(b: &Buehne) {
        b.warten();
        for _ in 0..100 { if app(|a| !a.vaults.is_empty()) { break; } b.warten(); }
        assert!(app(|a| !a.vaults.is_empty()), "Tresor nicht geöffnet");

        // Übersicht „Vorlagen“ über den Knopf der Kartentyp-Seite
        app(|a| a.nav_foot("templates"));
        b.warten();
        let w = app(|a| a.w());
        assert_eq!(w.get_content().as_str(), "templates");
        assert!(w.global::<Dg>().get_templates().row_count() >= 8);
        b.bild("g1_vorlagen");

        // Deutscher Reisepass im Generator
        w.global::<Dg>().invoke_open_template(0);
        b.warten();
        assert!(w.global::<Dg>().get_open());
        b.bild("g2_generator");

        // Kasten „1. Name“ (Nr. 7) wählen und ziehen: Lage danach im Raster 2 mm
        let i = mit_gen(|g| g.t.vorn.kaesten.iter().position(|k| k.feld == "Surname")).flatten().unwrap();
        let k = kasten(i);
        let d = w.global::<Dg>();
        // Linke obere Ecke des Kastens auf dem Bildschirm suchen: erster Punkt, an dem ein Klick ihn wählt.
        let klick = |x: f32, y: f32| {
            let p = slint::LogicalPosition::new(x, y);
            b.maus(WindowEvent::PointerMoved { position: p });
            b.maus(WindowEvent::PointerPressed { position: p, button: PointerEventButton::Left });
            b.maus(WindowEvent::PointerReleased { position: p, button: PointerEventButton::Left });
            d.get_sel() == i as i32
        };
        let mut start = None;
        'suche: for y in (90..720).step_by(3) {
            for x in (24..940).step_by(3) {
                if klick(x as f32, y as f32) { start = Some((x as f32, y as f32)); break 'suche; }
            }
        }
        let (x0, y0) = start.expect("Kasten „Name“ nicht gefunden");
        // Maßstab: rechte Kante des Kastens in derselben Zeile
        let mut x1 = x0;
        while klick(x1 + 1.0, y0 + 2.0) { x1 += 1.0; }
        let skala = (x1 + 1.0 - x0) / k.b as f32;
        assert!(skala > 2.0, "Maßstab {skala}");
        b.ziehen((x0 + 10.0, y0 + 5.0), (x0 + 10.0 + 6.0 * skala, y0 + 5.0 + 4.0 * skala));
        let k2 = kasten(i);
        assert!(k2.x > k.x && k2.y > k.y, "Kasten nicht verschoben: {:?} → {:?}", (k.x, k.y), (k2.x, k2.y));
        assert!((k2.x / vorlagen::RASTER).fract().abs() < 1e-9 && (k2.y / vorlagen::RASTER).fract().abs() < 1e-9, "nicht im Raster");
        b.bild("g3_gezogen");

        // Anfasser unten rechts: schmaler und höher ziehen
        let ex = x0 + ((k2.x + k2.b - k.x) as f32) * skala - 1.0;
        let ey = y0 + ((k2.y + k2.h - k.y) as f32) * skala - 1.0;
        b.ziehen((ex, ey), (ex - 10.0 * skala, ey + 4.0 * skala));
        let k3 = kasten(i);
        assert!(k3.b < k2.b && k3.h > k2.h, "Größe nicht geändert: {:?} → {:?}", (k2.b, k2.h), (k3.b, k3.h));
        b.bild("g4_groesse");

        // Eigenschaft rechts: Schriftgröße
        d.invoke_prop("size".into(), "3,5".into());
        b.warten();
        assert_eq!(kasten(i).groesse, 3.5);

        // Speichern: eigene JSON-Vorlage im Ordner „vorlagen“
        d.invoke_save();
        b.warten();
        let dateien: Vec<_> = std::fs::read_dir(vorlagen::ordner()).unwrap().flatten().collect();
        assert_eq!(dateien.len(), 1, "genau eine gespeicherte Vorlage");
        let t = Vorlage::lesen(&std::fs::read_to_string(dateien[0].path()).unwrap()).unwrap();
        assert_eq!(t.id, "de-reisepass");
        assert_eq!(t.vorn.kaesten[i].groesse, 3.5);
        b.bild("g5_gespeichert");
        d.invoke_close();
        b.warten();
        assert!(!d.get_open());
        b.bild("g6_vorlagen_eigene");
        let gespeichert = vorlagen::alle().into_iter().find(|t| t.id == "de-reisepass").unwrap();
        assert!(gespeichert.eigene && gespeichert.aktiv, "bearbeitete eingebaute Vorlage bleibt aktiv");

        // Neue Vorlage (Kopie): inaktiv; Schließen ohne Speichern fragt nach
        d.invoke_new_template();
        b.warten();
        assert!(!d.get_t_active(), "Kopien starten inaktiv");
        d.invoke_side_changed(1);
        b.bild("g7_neu_rueckseite");
        d.invoke_close();
        b.warten();
        assert!(d.get_open() && d.get_ask_close(), "Abbrechen mit ungespeicherten Änderungen muss nachfragen");
        b.bild("g8_nachfrage");
        d.invoke_close_answer("save".into());
        b.warten();
        assert!(!d.get_open());
        let kopie = vorlagen::alle().into_iter().find(|t| t.id.starts_with("eigene-")).expect("Kopie gespeichert");
        assert!(!kopie.aktiv);
        assert_eq!(vorlagen::passend("", doks::DocKind::IdCard).unwrap().id, "allgemein-ausweis", "inaktive Kopie hat keinen Vorrang");
        b.bild("g9_vorlagen_kopie");
    }

    #[test]
    #[ignore]
    fn generator_im_speicher() {
        let ordner = PathBuf::from(std::env::var_os("CARDFOLD_PROBE").expect("CARDFOLD_PROBE: leerer Ordner"));
        let lauf = ordner.join(format!("lauf-{}", std::process::id()));
        std::fs::create_dir_all(&lauf).unwrap();
        let tresor = lauf.join("Probe.kdbx");
        Vault::create(&tresor, "nur-zum-testen-1", "Probe").unwrap();
        // SAFETY: der Test läuft allein, bevor weitere Threads die Umgebung lesen.
        unsafe {
            for k in ["APPDATA", "LOCALAPPDATA", "TEMP", "TMP"] { std::env::set_var(k, &lauf); }
            std::env::set_var("CARDFOLD_VORLAGEN", lauf.join("vorlagen"));
            std::env::set_var("CARDFOLD_OPEN", &tresor);
            std::env::set_var("CARDFOLD_PW", "nur-zum-testen-1");
        }
        let fenster = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        fenster.set_size(slint::PhysicalSize::new(BREIT, HOCH));
        let buehne = Buehne { fenster, post: Arc::default(), start: Instant::now(), bilder: lauf };
        slint::platform::set_platform(Box::new(buehne)).expect("Plattform");
        super::super::main();
    }
}
