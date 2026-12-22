//! Sicherheitsübersicht auf dem Handy (eigener Bildschirm „sicherheit“, Menü ⋮ der Liste).
//! Gleiche Prüfung wie am PC (src/sicherheit.rs), komplett offline; Passwörter erscheinen nirgends.

use crate::*;
use crate::sicherheit::{self, Art, ARTEN};
use chrono::TimeZone;
use slint::{ModelRc, VecModel};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::Path;

thread_local! {
    /// Kennungen (uuid) der angezeigten Zeilen.
    static ZEILEN: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// Eintrag aus der Übersicht geöffnet: Schließen führt zurück zur Übersicht.
    static ZURUECK: Cell<bool> = const { Cell::new(false) };
    static FILTER: Cell<i32> = const { Cell::new(-1) };
}

fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> { ModelRc::new(VecModel::from(v)) }

/// Detail geschlossen: zurück zur Übersicht? (einmalig, danach wieder zur Liste)
pub fn zurueck() -> bool { ZURUECK.with(|z| z.replace(false)) }

/// Grenze für „sehr alt“ (Tage) aus files/sicherheit.json.
fn alt_tage(dir: &Path) -> i64 {
    std::fs::read_to_string(dir.join("sicherheit.json")).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|j| j.get("oldDays").and_then(|x| x.as_i64())).filter(|d| sicherheit::ALT_TAGE.contains(d)).unwrap_or(sicherheit::ALT_VORGABE)
}

fn datum(t: chrono::NaiveDateTime) -> String {
    let l = chrono::Local.from_utc_datetime(&t);
    match sprache::aktuell() { 1 => l.format("%-m/%-d/%Y").to_string(), 2 => l.format("%-d/%-m/%Y").to_string(), _ => l.format("%-d.%-m.%Y").to_string() }
}

fn art_key(a: Art) -> &'static str {
    match a { Art::Schwach => "siWeak", Art::Mehrfach => "siReused", Art::Alt => "siOld", Art::Abgelaufen => "siExpired" }
}

fn art_icon(a: Art) -> &'static str {
    match a { Art::Schwach => "password_outlined", Art::Mehrfach => "copy_all_outlined", Art::Alt => "schedule", Art::Abgelaufen => "timer_outlined" }
}

fn alt_label(d: i64) -> String {
    match d {
        0 => tr("siOldOff"),
        182 => trf("siMonths", &[("n", "6")]),
        d => trf("siYears", &[("n", &(d / 365).to_string())]),
    }
}

/// Übersicht öffnen.
pub fn oeffnen() {
    FILTER.with(|f| f.set(-1));
    auffrischen();
    with_st(|s| s.w().set_screen(ss("sicherheit")));
}

/// Kacheln und Liste neu berechnen.
pub fn auffrischen() {
    let jetzt = chrono::Utc::now().naive_utc();
    let filter = FILTER.with(Cell::get);
    with_st(|s| {
        let alt = alt_tage(&s.data_dir);
        let Some(v) = s.vault.as_mut() else { return };
        let (live, _) = v.entries();
        let v = &*v;
        let typen: HashMap<String, types::CardType> = live.iter().map(|e| (e.type_id.clone(), typ(v, &e.type_id))).collect();
        let mut felder: Vec<String> = vec![];
        for e in &live { for f in sicherheit::pw_felder(e, &typen[&e.type_id]) { if !felder.contains(&f) { felder.push(f); } } }
        let fr: Vec<&str> = felder.iter().map(String::as_str).collect();
        let zeiten = v.pw_zeiten(&fr);
        let ks = sicherheit::kandidaten(&live, &zeiten, |e| typen[&e.type_id].clone(), |e| e.uuid.clone());
        let bericht = sicherheit::pruefen(&ks, jetzt, alt);
        drop(ks);
        let wahl = if filter >= 0 { ARTEN.get(filter as usize).copied() } else { None };
        let mut keys = vec![];
        let zeilen: Vec<SiZeile> = bericht.liste(wahl).into_iter().filter_map(|b| {
            let e = live.iter().find(|e| e.uuid == b.schluessel)?;
            let t = &typen[&e.type_id];
            let ort = if e.folder.is_empty() { tr("folderTop") } else { folder_path(&s.folders, &e.folder) };
            let feld = t.field(&b.feld).map(field_label).unwrap_or_else(|| b.feld.clone());
            let info = match b.art {
                Art::Schwach => tr(if b.stufe == 0 { "siWeakVery" } else { "siWeakInfo" }),
                Art::Mehrfach => trf("siReusedInfo", &[("n", &(b.anzahl - 1).to_string())]),
                Art::Alt => {
                    let (j, m) = sicherheit::alter(b.zeit.unwrap_or(jetzt), jetzt);
                    if j >= 1 { trf("siOldYears", &[("n", &j.to_string())]) } else { trf("siOldMonths", &[("n", &m.to_string())]) }
                }
                Art::Abgelaufen => trf("siExpiredOn", &[("date", &datum(b.zeit.unwrap_or(jetzt)))]),
            };
            keys.push(e.uuid.clone());
            let title = if e.title.is_empty() { tr("untitled") } else { e.title.clone() };
            Some(SiZeile { title: ss(title), sub: ss(format!("{ort} · {feld}")), info: ss(info), icon: ss(sym(&t.icon)), art: b.art.index() as i32, stufe: b.stufe as i32 })
        }).collect();
        ZEILEN.with(|z| *z.borrow_mut() = keys);
        let w = s.w();
        w.set_si_kacheln(model(ARTEN.iter().map(|a| SiKachel { n: bericht.anzahl(*a) as i32, label: ss(tr(art_key(*a))), icon: ss(icons::icon(art_icon(*a))) }).collect()));
        w.set_si_zeilen(model(zeilen));
        w.set_si_filter(filter);
        w.set_si_alt_optionen(model(sicherheit::ALT_TAGE.iter().map(|d| ss(alt_label(*d))).collect()));
        w.set_si_alt(sicherheit::ALT_TAGE.iter().position(|d| *d == alt).unwrap_or(2) as i32);
        let summe: usize = ARTEN.iter().map(|a| bericht.anzahl(*a)).sum();
        w.set_si_zusammenfassung(ss(trf("siSummary", &[("n", &bericht.geprueft.to_string())])));
        w.set_si_leer(ss(tr(if summe == 0 { "siAllGood" } else { "siNoneOfKind" })));
    });
}

fn waehlen(i: i32) {
    FILTER.with(|f| f.set(i));
    auffrischen();
}

fn alt_setzen(i: i32) {
    let Some(d) = sicherheit::ALT_TAGE.get(i.max(0) as usize).copied() else { return };
    if let Some(dir) = with_st(|s| s.data_dir.clone()) {
        let _ = std::fs::write(dir.join("sicherheit.json"), serde_json::json!({ "oldDays": d }).to_string());
    }
    auffrischen();
}

/// Zeile angetippt: Eintrag öffnen; Schließen führt zurück hierher.
fn zeile(i: i32) {
    let Some(uuid) = ZEILEN.with(|z| z.borrow().get(i.max(0) as usize).cloned()) else { return };
    ZURUECK.with(|z| z.set(true));
    open_uuid(&uuid);
}

pub fn verbinden(w: &AppWindow) {
    w.on_open_sicherheit(oeffnen);
    w.on_si_waehlen(waehlen);
    w.on_si_oeffnen(zeile);
    w.on_si_alt_geaendert(alt_setzen);
}
