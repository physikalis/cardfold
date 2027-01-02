//! Datenpakete importieren (Handy und Tablet): Bankdaten, Kartendesigns, Ausweisvorlagen, Logos und eigene
//! Bankdateien. Entspricht `daten_holen`, `daten_importieren`, `rueckfrage` und `paket_angewendet` in
//! src/bankdaten_ui.rs der PC-Fassung; Aufbau, Prüfung und Ablage liegen gemeinsam in src/datenpaket.rs.
//!
//! Ablauf: „Datei importieren …“ öffnet die Dateiauswahl (Android: Kotlin `pickDataFiles`, iPhone/iPad:
//! `cf_daten_waehlen` in ios/daten.m), die gewählten Dateien kommen als Kopien im Cache-Ordner hierher
//! (`gewaehlt`). Ein Paket ohne Unterschrift fragt vor dem Übernehmen nach
//! (Bestätigungsdialog der App); die übrigen Dateien warten, bis die Frage beantwortet ist.

use crate::bankdaten::{self, Bankdaten};
use crate::datenpaket::{self, Art, Fehler, Paket};
use crate::{bank, datenort, edit, flash, open_url, ss, templates, tr, trf, with_st};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;

thread_local! {
    /// Noch nicht bearbeitete gewählte Dateien.
    static SCHLANGE: RefCell<VecDeque<PathBuf>> = const { RefCell::new(VecDeque::new()) };
    /// Paket, das auf die Antwort der Rückfrage wartet (Dateiname, Inhalt).
    static WARTET: RefCell<Option<(String, Vec<u8>)>> = const { RefCell::new(None) };
    /// Darunter gefundene Wappen; sie gehen am Ende gesammelt in den Wappen-Import.
    static WAPPEN: RefCell<Vec<(String, Result<Vec<u8>, crate::i18n::Fehler>)>> = const { RefCell::new(Vec::new()) };
    /// Meldungen des laufenden Imports.
    static MELDUNGEN: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// „Im Browser holen“: öffnet die Adressen der Pakete im Browser. Cardfold lädt nichts selbst.
pub fn holen() {
    let offen: Vec<&str> = Art::ALLE.iter().filter_map(|a| a.adresse()).collect();
    if offen.is_empty() { flash(tr("dataNoLink")); return; }
    for adresse in offen { open_url(adresse); }
    flash(tr("dataDownloadHint"));
}

/// iPhone/iPad: je Paket ein Knopf. iOS öffnet nur die erste von mehreren Adressen, weil die App danach
/// nicht mehr vorn ist. 0 = Bankdaten, 1 = Kartendesigns, 2 = Ausweisvorlagen.
pub fn holen_art(nr: i32) {
    let art = match nr { 0 => Art::Bankdaten, 1 => Art::Designs, 2 => Art::Vorlagen, _ => return };
    let Some(adresse) = art.adresse() else { flash(tr("dataNoLink")); return };
    flash(tr("dataDownloadHint"));
    open_url(adresse);
}

/// Die gewählten Dateien (Pfade im Cache-Ordner, `<Nummer>-<Dateiname>`) prüfen und übernehmen.
pub fn gewaehlt(pfade: Vec<PathBuf>) {
    if pfade.is_empty() || crate::anhang::dateien(&pfade) { return; }
    // Eine neue Auswahl kann es nur ohne offene Rückfrage geben. Wartet hier noch ein Paket, ist sein Dialog
    // beim Sperren verworfen worden: alles Alte fallen lassen, sonst bliebe die Schlange für immer stehen.
    if WARTET.with(|w| w.borrow_mut().take()).is_some() {
        SCHLANGE.with(|q| q.borrow_mut().clear());
        MELDUNGEN.with(|m| m.borrow_mut().clear());
    }
    SCHLANGE.with(|q| q.borrow_mut().extend(pfade));
    weiter();
}

/// Anzeigename: ohne die vorangestellte Nummer, die die Dateiauswahl vergibt.
pub(crate) fn dateiname(p: &Path) -> String {
    let n = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    match n.split_once('-') { Some((k, rest)) if !k.is_empty() && k.chars().all(|c| c.is_ascii_digit()) => rest.to_string(), _ => n }
}

fn jetzt() -> String { chrono::Local::now().format("%Y-%m-%dT%H:%M").to_string() }

fn meldung(text: String) { MELDUNGEN.with(|m| m.borrow_mut().push(text)); }

/// Nächste Datei der Schlange; hält an, wenn eine Rückfrage offen ist.
fn weiter() {
    if WARTET.with(|w| w.borrow().is_some()) { return; }
    loop {
        let Some(pfad) = SCHLANGE.with(|q| q.borrow_mut().pop_front()) else { fertig(); return };
        let name = dateiname(&pfad);
        let gelesen = std::fs::read(&pfad);
        let _ = std::fs::remove_file(&pfad);
        if gelesen.as_ref().is_ok_and(|b| crate::wappen::erkannt(&name, b)) {
            WAPPEN.with(|w| w.borrow_mut().push((name, gelesen.map_err(|e| crate::i18n::Fehler::neu("wappenErrRead", e.to_string())))));
            continue;
        }
        match gelesen.map_err(|e| Fehler::Speichern(e.to_string())).and_then(|b| datenpaket::datei_zu_paket(&name, &b, &jetzt())) {
            Ok(inhalt) => if !versuchen(&name, inhalt, false) { return },
            Err(e) => meldung(format!("{name}: {e}")),
        }
    }
}

/// Ein Paket prüfen und übernehmen. `false` = die Rückfrage ist offen, die Schlange wartet.
fn versuchen(name: &str, inhalt: Vec<u8>, bestaetigt: bool) -> bool {
    let ordner = datenort::config_dir();
    let eingebaut = Bankdaten::eingebaut().stand;
    let mut frage: Option<String> = None;
    let r = datenpaket::importieren(&inhalt, &ordner, &eingebaut, |p| {
        if bestaetigt { return true; }
        frage = Some(rueckfrage_text(p));
        false
    });
    match r {
        Ok(p) => meldung(angewendet(&p, &ordner)),
        Err(Fehler::Abgelehnt) => {
            if let Some(text) = frage {
                WARTET.with(|w| *w.borrow_mut() = Some((name.to_string(), inhalt)));
                edit::ask(tr("dataConfirmTitle"), text, tr("yes"), false, edit::ConfirmAct::Daten);
                return false;
            }
        }
        Err(e) => meldung(format!("{name}: {e}")),
    }
    true
}

/// Antwort „Ja“ auf die Rückfrage: das wartende Paket übernehmen, dann mit der Schlange weitermachen.
pub fn bestaetigt() {
    if let Some((name, inhalt)) = WARTET.with(|w| w.borrow_mut().take()) { versuchen(&name, inhalt, true); }
    weiter();
}

/// Antwort „Abbrechen“ auf die Rückfrage: das Paket verwerfen, mit der Schlange weitermachen.
pub fn abgelehnt() {
    WARTET.with(|w| *w.borrow_mut() = None);
    weiter();
}

fn tag(stand: &str) -> String { crate::i18n::datum_aus_iso(stand, crate::sprache::aktuell()) }

/// Rückfrage vor einem Paket ohne Unterschrift.
fn rueckfrage_text(p: &Paket) -> String {
    let quelle = if p.quelle.is_empty() { tr("dataSourceUnknown") } else { p.quelle.clone() };
    trf("dataConfirmText", &[("what", &tr(p.art.name_schluessel())), ("date", &tag(&p.stand)),
        ("count", &p.dateien.len().to_string()), ("source", &quelle)])
}

/// Ein geprüftes, abgelegtes Paket in Betrieb nehmen; gibt die Meldung dazu zurück.
fn angewendet(p: &Paket, ordner: &Path) -> String {
    with_st(|s| {
        match p.art {
            // Liste samt eigenen Ergänzungen neu aufbauen; bei neuer Liste dient die alte zum Vergleich
            // („Aktualisierte Daten verfügbar“), bei eigenen Ergänzungen bleibt der bisherige Vergleich.
            Art::Bankdaten | Art::Eigene => {
                let alt = bank::daten(s);
                let neu = Rc::new(bankdaten::laden(Some(ordner)));
                if p.art == Art::Bankdaten { s.daten_bisher = Some(alt); }
                s.daten = Some(neu);
            }
            Art::Designs => s.tpl = Rc::new(templates::Templates::load_mit(&datenpaket::designs(crate::embedded_logos::DESIGNS, ordner))),
            Art::Vorlagen => crate::vorlagen::neu_laden(),
            Art::Logos => crate::logos_anmelden(&s.data_dir),
        }
        s.img_cache.clear();
    });
    trf("dataImported", &[("what", &tr(p.art.name_schluessel())), ("date", &tag(&p.stand))])
}

/// Schlange leer: Meldungen zeigen, Liste und Stand in den Einstellungen auffrischen.
fn fertig() {
    let text = MELDUNGEN.with(|m| m.borrow_mut().drain(..).collect::<Vec<_>>().join("\n"));
    let fenster = with_st(|s| {
        let d = bank::daten(s);
        let w = s.w();
        w.set_st_bankdaten(ss(stand_text(Some(&*d))));
        w.set_st_eigene(eigene_da());
        w.set_st_logos(logos_da());
        w
    });
    if let Some(w) = fenster { crate::texte_neu(&w); }
    if !text.is_empty() { flash(text); }
    let wappen = WAPPEN.with(|w| std::mem::take(&mut *w.borrow_mut()));
    if !wappen.is_empty() { crate::wappen_uebernehmen(wappen); }
}

/// Welche Designs und Logos die Karten und Ordner des offenen Tresors brauchen (wie `bedarfsliste` am PC).
pub fn bedarfsliste() -> Option<String> {
    with_st(|s| {
        let karten = s.vault.as_mut()?.entries().0;
        let v = s.vault.as_ref()?;
        let logo_dir = s.data_dir.join("logos");
        let mut designs = std::collections::BTreeSet::new();
        let logos = crate::logolager::mitschreiben(|| {
            for e in karten.iter().filter(|e| !e.in_trash) {
                let t = crate::typ(v, &e.type_id);
                if !t.show_as_card && e.design.is_none() { continue; }
                let d = crate::design_of(s, e, &t);
                for back in [false, true] { crate::sonder::bild(Some(v), &logo_dir, &d, e, &t, back, true, false, s.cfg.style(), &[]); }
                designs.insert(d.id);
            }
            for f in v.folders() { if let Some(b) = f.icon.strip_prefix("bank:") { crate::bank_logo(&logo_dir, b); } }
        });
        crate::logolager::bedarfsliste(&designs, &logos)
    }).flatten()
}

/// „Bedarfsliste speichern …“
pub fn bedarfsliste_speichern() {
    match bedarfsliste() {
        Some(text) => crate::sprache::text_speichern(crate::logolager::BEDARF_DATEI, &text, false),
        None => flash(tr("logoListEmpty")),
    }
}

/// Knopf „Importierte Logos löschen“: erst nachfragen.
pub fn logos_loeschen_fragen() {
    edit::ask(tr("logosDelete"), tr("logosDeleteAsk"), tr("delete"), true, edit::ConfirmAct::Logos);
}

/// Rückfrage bejaht: importierte Logos entfernen, eingebaute bleiben.
pub fn logos_loeschen() {
    with_st(|s| {
        match datenpaket::logos_loeschen(&datenort::config_dir(), &s.data_dir.join("logos")) {
            Ok(()) => { crate::logos_anmelden(&s.data_dir); s.img_cache.clear(); meldung(tr("logosDeleted")); }
            Err(e) => meldung(e.to_string()),
        }
    });
    fertig();
}

pub fn logos_da() -> bool { datenpaket::logos_da(&datenort::config_dir()) }

pub fn eigene_da() -> bool { datenpaket::eigene_da(&datenort::config_dir()) }

/// Knopf „Eigene Bankdaten löschen“: erst nachfragen.
pub fn eigene_loeschen_fragen() {
    edit::ask(tr("dataOwnDelete"), tr("dataOwnDeleteAsk"), tr("delete"), true, edit::ConfirmAct::EigeneBankdaten);
}

/// Rückfrage bejaht: Dateien löschen und die Liste ohne sie neu aufbauen.
pub fn eigene_loeschen() {
    let ordner = datenort::config_dir();
    match datenpaket::eigene_loeschen(&ordner) {
        Ok(()) => { with_st(|s| { s.daten = Some(Rc::new(bankdaten::laden(Some(&ordner)))); s.img_cache.clear(); }); meldung(tr("dataOwnDeleted")); }
        Err(e) => meldung(e.to_string()),
    }
    fertig();
}

/// Die Zeilen unter „Bankdaten, Kartendesigns und Logos“ in den Einstellungen: Stand der Liste und der
/// importierten Pakete. Ohne geladene Liste wird sie dafür einmal gelesen.
pub fn stand_text(daten: Option<&Bankdaten>) -> String {
    let dir = datenort::config_dir();
    let stand = daten.map(|d| d.stand.clone()).unwrap_or_else(|| bankdaten::laden(Some(&dir)).stand);
    let mut text = trf("bankDataState", &[("date", &tag(&stand))]);
    for art in [Art::Designs, Art::Logos, Art::Eigene, Art::Vorlagen] {
        if let Some(s) = datenpaket::stand_der_datei(art, &dir) {
            text = format!("{text}\n{}{}{}", tr(art.name_schluessel()), tr("colon"), trf("bankDataState", &[("date", &tag(&s))]));
        }
    }
    text
}
