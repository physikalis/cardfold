//! Sicherheitsübersicht am PC (Seitenleiste → Menü „Sicherheit“): Kacheln und Liste über alle offenen Tresore.
//! Rechnet nur im Speicher; Passwörter erscheinen weder in der Oberfläche noch in Protokollen.

use super::*;
use crate::sicherheit::{self, Art, ARTEN};
use std::cell::{Cell, RefCell};

thread_local! {
    /// Kennungen („Tresor::uuid“) der angezeigten Zeilen, in derselben Reihenfolge.
    static ZEILEN: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// Eintrag aus der Übersicht geöffnet: „←“ führt zurück zur Übersicht.
    static ZURUECK: Cell<bool> = const { Cell::new(false) };
}

/// Aus der Übersicht geöffnet? (für den Rückweg der Detailansicht)
pub fn aus_uebersicht() -> bool { ZURUECK.with(Cell::get) }
pub fn rueckweg_loeschen() { ZURUECK.with(|z| z.set(false)); }

fn art_key(a: Art) -> &'static str {
    match a { Art::Schwach => "siWeak", Art::Mehrfach => "siReused", Art::Alt => "siOld", Art::Abgelaufen => "siExpired" }
}

fn art_icon(a: Art) -> SharedString {
    let w = |s: &str| SharedString::from(s);
    match a {
        Art::Schwach => w(crate::icons::icon("password_outlined")),
        Art::Mehrfach => w(crate::icons::icon("copy_all_outlined")),
        Art::Alt => w(crate::icons::icon("schedule")),
        Art::Abgelaufen => w(crate::icons::icon("timer_outlined")),
    }
}

impl App {
    /// Seite füllen (beim Öffnen, nach Änderungen, nach Wahl von Filter oder Grenze).
    pub(crate) fn si_refresh(&mut self) {
        let jetzt = chrono::Utc::now().naive_utc();
        let alt = self.st.pw_old_days;
        // Zeitangaben je Tresor (Verlauf und Ablaufdatum stehen nur in der Datei)
        let mut zeiten = vec![];
        for o in &self.vaults {
            let mut felder: Vec<String> = vec![];
            for e in &o.live { for f in sicherheit::pw_felder(e, &o.type_of(&e.type_id)) { if !felder.contains(&f) { felder.push(f); } } }
            let fr: Vec<&str> = felder.iter().map(String::as_str).collect();
            zeiten.push(o.v.pw_zeiten(&fr));
        }
        let mut ks = vec![];
        for (vi, o) in self.vaults.iter().enumerate() {
            ks.extend(sicherheit::kandidaten(&o.live, &zeiten[vi], |e| o.type_of(&e.type_id), |e| format!("{vi}::{}", e.uuid)));
        }
        let bericht = sicherheit::pruefen(&ks, jetzt, alt);
        drop(ks);
        let w = self.w();
        let filter = w.get_si_filter();
        let kacheln: Vec<SiKachel> = ARTEN.iter().map(|a| SiKachel { n: bericht.anzahl(*a) as i32, label: ss(self.t(art_key(*a))), icon: art_icon(*a) }).collect();
        w.set_si_kacheln(model(kacheln));
        let wahl = ARTEN.get(filter.max(-1) as usize).copied().filter(|_| filter >= 0);
        let mehrere = self.vaults.len() > 1;
        let mut keys = vec![];
        let zeilen: Vec<SiZeile> = bericht.liste(wahl).into_iter().filter_map(|b| {
            let (vi, uuid) = parse_key(&b.schluessel);
            let o = self.vaults.get(vi)?;
            let e = o.entry(&uuid)?;
            let t = o.type_of(&e.type_id);
            let title = if e.title.is_empty() { self.t("untitled") } else { e.title.clone() };
            let mut ort = vec![];
            if mehrere { ort.push(o.v.name()); }
            ort.push(if e.folder.is_empty() { self.t("folderTop") } else { self.folder_path_pub(vi, &e.folder) });
            let feld = t.field(&b.feld).map(|f| self.field_label(f)).unwrap_or_else(|| b.feld.clone());
            ort.push(feld);
            let info = match b.art {
                Art::Schwach => self.t(if b.stufe == 0 { "siWeakVery" } else { "siWeakInfo" }),
                Art::Mehrfach => self.tf("siReusedInfo", &[("n", &(b.anzahl - 1).to_string())]),
                Art::Alt => {
                    let (j, m) = sicherheit::alter(b.zeit.unwrap_or(jetzt), jetzt);
                    if j >= 1 { self.tf("siOldYears", &[("n", &j.to_string())]) } else { self.tf("siOldMonths", &[("n", &m.to_string())]) }
                }
                Art::Abgelaufen => self.tf("siExpiredOn", &[("date", &self.fmt_date(b.zeit.unwrap_or(jetzt)))]),
            };
            keys.push(b.schluessel.clone());
            Some(SiZeile { title: ss(title), sub: ss(ort.join(" · ")), info: ss(info), icon: ss(type_icon(&t.icon)), art: b.art.index() as i32, stufe: b.stufe as i32 })
        }).collect();
        ZEILEN.with(|z| *z.borrow_mut() = keys);
        w.set_si_zeilen(model(zeilen));
        w.set_si_alt_optionen(smodel(sicherheit::ALT_TAGE.iter().map(|d| self.si_alt_label(*d)).collect()));
        w.set_si_alt(sicherheit::ALT_TAGE.iter().position(|d| *d == alt).unwrap_or(2) as i32);
        let summe: usize = ARTEN.iter().map(|a| bericht.anzahl(*a)).sum();
        w.set_si_zusammenfassung(ss(self.tf("siSummary", &[("n", &bericht.geprueft.to_string())])));
        w.set_si_leer(ss(if summe == 0 { self.t("siAllGood") } else { self.t("siNoneOfKind") }));
    }

    fn si_alt_label(&self, d: i64) -> String {
        match d {
            0 => self.t("siOldOff"),
            182 => self.tf("siMonths", &[("n", "6")]),
            d => self.tf("siYears", &[("n", &(d / 365).to_string())]),
        }
    }

    /// Kachel angetippt: nur diese Art zeigen (nochmal = alle).
    pub(crate) fn si_waehlen(&mut self, i: i32) {
        self.w().set_si_filter(i);
        self.si_refresh();
    }

    pub(crate) fn si_alt(&mut self, i: i32) {
        let Some(d) = sicherheit::ALT_TAGE.get(i.max(0) as usize) else { return };
        self.st.pw_old_days = *d;
        self.st.save();
        self.si_refresh();
    }

    /// Zeile angetippt: Eintrag in seinem Ordner öffnen; „←“ führt zurück zur Übersicht.
    pub(crate) fn si_oeffnen(&mut self, i: i32) {
        let Some(key) = ZEILEN.with(|z| z.borrow().get(i.max(0) as usize).cloned()) else { return };
        let (vi, uuid) = parse_key(&key);
        let Some(e) = self.entry_at(vi, &uuid).cloned() else { return };
        let p = self.vaults[vi].v.path.clone();
        self.go(Target::Section(p, format!("{}{}", baum_ui::FOLDER_SEC, e.folder)));
        ZURUECK.with(|z| z.set(true));
        self.tile_clicked(&key);
    }
}
