//! Beliebige Dateien am Eintrag (Handy und Tablet): anhängen, ansehen, speichern; dazu die Schlagwörter im Editor.
//! Entspricht `ed_attach*`, `d_attachment` und `ed_tag_*` in src/main.rs der PC-Fassung.
//!
//! Auswahl: dieselbe wie für Datenpakete (Android `pickDataFiles`, iPhone/iPad `cf_daten_waehlen`); die Kopien im
//! Cache-Ordner werden gleich nach dem Lesen gelöscht. Ausgabe: „Speichern unter“ des Systems (`orte::ausgeben`).

use crate::{ablauf, edit, flash, orte, tr, trf, with_st, AppWindow, St};
use slint::{ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

/// Mehr nimmt die Dateiauswahl nicht vollständig an (MainActivity.kt schneidet darüber ab).
const HOECHSTENS: u64 = 200 * 1024 * 1024;

/// Wofür die nächste gewählte Datei gedacht ist; ohne Angabe ist es ein Datenpaket (daten.rs).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Wofuer { Anhang, Schluesseldatei, Entsperren, Vorlage }

type Danach = fn(Vec<u8>);

thread_local! {
    static WOFUER: RefCell<Option<Wofuer>> = const { RefCell::new(None) };
    /// Datei, die auf den gewählten Speicherort wartet, und was nach gelungenem Speichern folgt.
    static AUSGABE: RefCell<Option<(Vec<u8>, Option<Danach>)>> = const { RefCell::new(None) };
}

fn liste(v: Vec<String>) -> ModelRc<SharedString> { Rc::new(VecModel::from(v.into_iter().map(SharedString::from).collect::<Vec<_>>())).into() }

/// Dateiauswahl des Systems öffnen; weiter geht es in `dateien`.
pub fn waehlen(w: Wofuer) {
    WOFUER.with(|x| *x.borrow_mut() = Some(w));
    #[cfg(target_os = "ios")]
    crate::ios::daten_waehlen();
    crate::call_void("pickDataFiles");
}

/// Auswahl abgebrochen oder erledigt: Die nächste gilt wieder einem Datenpaket.
pub fn auswahl_vergessen() { WOFUER.with(|x| *x.borrow_mut() = None); }

/// Beim Sperren: nichts Entschlüsseltes behalten.
pub fn vergessen() {
    auswahl_vergessen();
    AUSGABE.with(|a| *a.borrow_mut() = None);
}

/// Gewählte Dateien übernehmen; `false`, wenn die Auswahl nicht von hier kam.
pub fn dateien(pfade: &[PathBuf]) -> bool {
    let Some(w) = WOFUER.with(|x| x.borrow_mut().take()) else { return false };
    let mut unlesbar = false;
    let mut gelesen = vec![];
    for p in pfade {
        let passt = std::fs::metadata(p).is_ok_and(|m| m.len() <= HOECHSTENS);
        match passt.then(|| std::fs::read(p).ok()).flatten() {
            Some(b) => gelesen.push((crate::daten::dateiname(p), b)),
            None => unlesbar = true,
        }
        let _ = std::fs::remove_file(p);
    }
    if unlesbar { flash(tr("andFileUnreadable")); }
    match w {
        Wofuer::Anhang => for (n, b) in gelesen { anhaengen(n, b); },
        Wofuer::Schluesseldatei => if let Some((_, b)) = gelesen.into_iter().next() { crate::schluessel::verwenden(b); },
        Wofuer::Entsperren => if let Some((_, b)) = gelesen.into_iter().next() { crate::schluessel::zum_entsperren(b); },
        Wofuer::Vorlage => crate::vorlagen_handy::einlesen(gelesen),
    }
    true
}

// ---- Editor --------------------------------------------------------------------------------------

/// Anhänge, wie sie nach dem Speichern aussehen: gespeicherte ohne entfernte, dazu neu angehängte.
fn anhaenge(ed: &edit::Ed) -> Vec<String> {
    let mut v: Vec<String> = ed.work.attachments.iter().filter(|n| !ed.removed.contains(n)).cloned().collect();
    for (n, _) in &ed.pending { if !v.contains(n) { v.push(n.clone()); } }
    v
}

/// Vorschläge: Schlagwörter des Tresors und der Kategorien, ohne die schon vergebenen.
fn vorschlaege(s: &mut St) -> Vec<String> {
    let Some(v) = s.vault.as_mut() else { return vec![] };
    let mut alle: Vec<String> = ablauf::categories(v).into_iter().map(|c| c.tag).filter(|t| !t.is_empty()).collect();
    for e in v.entries().0 { alle.extend(e.tags); }
    alle.sort_by_key(|t| t.to_lowercase());
    alle.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    if let Some(ed) = s.ed.as_ref() { alle.retain(|t| !ed.work.tags.iter().any(|x| x.eq_ignore_ascii_case(t))); }
    alle.iter().map(|t| crate::i18n::tag_zeigen(t, crate::sprache::aktuell())).collect()
}

/// Anhänge und Schlagwörter des Editors anzeigen.
pub fn zeigen(s: &mut St) {
    let vor = vorschlaege(s);
    let Some(ed) = s.ed.as_ref() else { return };
    let w = s.w();
    w.set_ed_attachments(liste(anhaenge(ed)));
    w.set_ed_tags(liste(ed.work.tags.iter().map(|t| crate::i18n::tag_zeigen(t, crate::sprache::aktuell())).collect()));
    w.set_ed_tag_suggest(liste(vor));
}

fn anhaengen(name: String, bytes: Vec<u8>) {
    let ok = with_st(|s| {
        let Some(ed) = s.ed.as_mut() else { return false };
        ed.pending.retain(|(n, _)| *n != name);
        ed.removed.retain(|n| *n != name);
        ed.pending.push((name.clone(), bytes));
        ed.dirty = true;
        zeigen(s);
        true
    });
    if ok == Some(true) { flash(trf("attachAdded", &[("name", &name)])); }
}

fn entfernen(i: usize) {
    with_st(|s| {
        let Some(ed) = s.ed.as_mut() else { return };
        let Some(name) = anhaenge(ed).get(i).cloned() else { return };
        ed.pending.retain(|(n, _)| *n != name);
        if ed.work.attachments.contains(&name) && !ed.removed.contains(&name) { ed.removed.push(name); }
        ed.dirty = true;
        zeigen(s);
    });
}

fn tag_neu(tag: &str) {
    let tag = crate::i18n::tag_speichern(tag.trim().trim_start_matches('#').trim(), crate::sprache::aktuell());
    with_st(|s| {
        let Some(ed) = s.ed.as_mut() else { return };
        if tag.is_empty() || ed.work.tags.iter().any(|t| t.eq_ignore_ascii_case(&tag)) { return; }
        ed.work.tags.push(tag);
        ed.dirty = true;
        zeigen(s);
    });
}

fn tag_weg(i: usize) {
    with_st(|s| {
        let Some(ed) = s.ed.as_mut() else { return };
        if i < ed.work.tags.len() { ed.work.tags.remove(i); ed.dirty = true; }
        zeigen(s);
    });
}

// ---- Details -------------------------------------------------------------------------------------

/// Anhang des offenen Eintrags: Titel des Eintrags, Name und Inhalt.
fn anhang(i: usize) -> Option<(String, String, Vec<u8>)> {
    with_st(|s| {
        let uuid = s.detail.as_ref()?.uuid.clone();
        let v = s.vault.as_mut()?;
        let e = v.entries().0.into_iter().find(|e| e.uuid == uuid)?;
        let name = e.attachments.get(i)?.clone();
        let b = v.attachment(&uuid, &name)?;
        Some((e.title, name, b))
    }).flatten()
}

/// Antippen: Fotos in Cardfold zeigen, alles andere speichern (Cardfold legt nichts von selbst unverschlüsselt ab).
fn antippen(i: usize) {
    let Some((titel, name, b)) = anhang(i) else { return };
    if image::guess_format(&b).is_ok_and(|f| matches!(f, image::ImageFormat::Png | image::ImageFormat::Jpeg)) {
        crate::foto_zeigen_mit(if titel.trim().is_empty() { name } else { format!("{titel} · {name}") }, b);
    } else {
        ausgeben(&name, b);
    }
}

fn speichern(i: usize) { if let Some((_, name, b)) = anhang(i) { ausgeben(&name, b); } }

// ---- Ausgabe -------------------------------------------------------------------------------------

/// Datei über „Speichern unter“ ausgeben; die Antwort kommt über `ausgegeben`.
pub fn ausgeben(name: &str, inhalt: Vec<u8>) { abgeben(name, inhalt, None); }

/// Wie `ausgeben`; `danach` läuft nur, wenn die Datei wirklich gespeichert ist.
pub fn ausgeben_dann(name: &str, inhalt: Vec<u8>, danach: Danach) { abgeben(name, inhalt, Some(danach)); }

fn abgeben(name: &str, inhalt: Vec<u8>, danach: Option<Danach>) {
    orte::ausgeben(name, &inhalt);
    AUSGABE.with(|a| *a.borrow_mut() = Some((inhalt, danach)));
}

/// Speicherort gewählt (`None` = abgebrochen). iOS hat die Datei dann schon selbst abgelegt.
pub fn ausgegeben(uri: Option<String>, anzeige: String) {
    let wartet = AUSGABE.with(|a| a.borrow_mut().take());
    let (Some(uri), Some((inhalt, danach))) = (uri, wartet) else { return };
    std::thread::spawn(move || {
        let ok = cfg!(target_os = "ios") || orte::schreiben_nach(&uri, &inhalt);
        let _ = slint::invoke_from_event_loop(move || {
            flash(trf(if ok { "andCopySaved" } else { "andWriteToFailed" }, &[("place", &anzeige)]));
            if let (true, Some(f)) = (ok, danach) { f(inhalt); }
        });
    });
}

/// Wartende Ausgabe (nur für den Oberflächentest).
#[cfg(test)]
pub fn ausgabe() -> Option<Vec<u8>> { AUSGABE.with(|a| a.borrow().as_ref().map(|(b, _)| b.clone())) }

pub fn connect(w: &AppWindow) {
    w.on_ed_attach(|| waehlen(Wofuer::Anhang));
    w.on_ed_attach_remove(|i| entfernen(i.max(0) as usize));
    w.on_ed_tag_add(|t| tag_neu(&t));
    w.on_ed_tag_remove(|i| tag_weg(i.max(0) as usize));
    w.on_d_attachment(|i| antippen(i.max(0) as usize));
    w.on_d_attachment_save(|i| speichern(i.max(0) as usize));
}
