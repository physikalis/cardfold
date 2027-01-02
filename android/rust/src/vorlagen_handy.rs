//! Ausweisvorlagen und Designgenerator auf Handy und Tablet. Regeln und Bedienlogik sind dieselben wie am PC
//! (src/generator_ui.rs); hier steht nur, was die Umgebung liefert, dazu Vorlagen einlesen und ausgeben.

use crate::{anhang, card, doks, flash, ss, tr, trf, vorlagen, with_st, AppWindow, Dg, DgBox, DgTpl, Vorlagen};
use slint::{ComponentHandle, Image, Model, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::collections::HashMap;

#[path = "../../../src/generator_ui.rs"]
mod oberflaeche;
pub(crate) use oberflaeche::mit_gen;

struct Kartenbilder;
impl Kartenbilder { fn clear(&self) { with_st(|s| s.img_cache.clear()); } }

/// Was `generator_ui.rs` vom Programm braucht.
pub(crate) struct App { cache: Kartenbilder }

impl App {
    fn w(&self) -> AppWindow { with_st(|s| s.w()).expect("Fenster") }
    /// Kacheln sind am Handy knapp halb so breit wie am PC; mehr als doppelte Dichte kostet nur Speicher.
    fn scale(&self) -> f32 { self.w().window().scale_factor().min(2.0) * 0.48 }
    fn t(&self, k: &str) -> String { tr(eigener_text(k)) }
    fn tf(&self, k: &str, a: &[(&str, &str)]) -> String { trf(eigener_text(k), a) }
    fn name_lokal(&self, n: &str) -> String { crate::i18n::name(n, crate::sprache::aktuell()) }
    fn snack(&mut self, text: String, _knopf: Option<()>) { flash(text); }
}

/// Texte, die am Handy anders lauten (antippen statt anklicken, kein Dateipfad).
fn eigener_text(k: &str) -> &str {
    match k { "genNoSelection" => "genNoSelectionApp", "tplSaved" => "tplSavedApp", _ => k }
}

fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> { ModelRc::new(VecModel::from(v)) }
fn smodel(v: Vec<String>) -> ModelRc<SharedString> { model(v.into_iter().map(ss).collect()) }
fn with_app(f: impl FnOnce(&mut App) + 'static) { f(&mut App { cache: Kartenbilder }) }

fn zeigen() {
    with_st(|s| s.w().set_screen(ss("vorlagen")));
    with_app(|a| a.vorlagen_refresh());
}

/// Zurück-Taste: Nachfrage, dann Generator, dann Übersicht schließen.
pub fn zurueck() {
    let Some(w) = with_st(|s| s.w()) else { return };
    let d = w.global::<Dg>();
    if d.get_open() && d.get_ask_close() { d.set_ask_close(false); return; }
    if d.get_open() { d.invoke_close(); return; }
    oberflaeche::kacheln_leeren();
    d.set_templates(ModelRc::default());
    w.set_screen(ss(if with_st(|s| s.vault.is_some()).unwrap_or(false) { "settings" } else { "unlock" }));
}

/// Gewählte Dateien als eigene Vorlagen übernehmen (JSON, wie sie auch der PC speichert).
pub fn einlesen(dateien: Vec<(String, Vec<u8>)>) {
    let mut meldungen = vec![];
    for (name, inhalt) in dateien {
        let gelesen = String::from_utf8(inhalt).ok().and_then(|s| vorlagen::Vorlage::lesen(&s))
            .filter(|t| [t.b, t.h].iter().all(|x| (20.0..=400.0).contains(x)));
        let Some(mut t) = gelesen else { meldungen.push(format!("{name}: {}", tr("andFileUnreadable"))); continue };
        // Gibt es diese eigene Vorlage schon, wird sie ersetzt.
        t.pfad = vorlagen::alle().into_iter().find(|x| x.eigene && x.id == t.id).and_then(|x| x.pfad);
        meldungen.push(match vorlagen::speichern(&mut t) {
            Ok(_) => trf("tplImported", &[("name", &t.name)]),
            Err(e) => format!("{name}: {e}"),
        });
    }
    with_st(|s| s.img_cache.clear());
    with_app(|a| a.vorlagen_refresh());
    if !meldungen.is_empty() { flash(meldungen.join("\n")); }
}

/// Offene Vorlage als Datei ausgeben, so wie sie gerade aussieht.
fn ausgeben() {
    let Some((name, text)) = mit_gen(|g| (g.t.name.clone(), g.t.json_text())) else { return };
    let name: String = name.chars().map(|c| if c.is_alphanumeric() || " -()".contains(c) { c } else { ' ' }).collect();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    anhang::ausgeben(&format!("{}.json", if name.is_empty() { tr("tplUnnamed") } else { name }), text.into_bytes());
}

pub fn connect(w: &AppWindow) {
    oberflaeche::wire(w);
    let g = w.global::<Vorlagen>();
    g.on_zeigen(zeigen);
    g.on_zurueck(zurueck);
    g.on_einlesen(|| anhang::waehlen(anhang::Wofuer::Vorlage));
    g.on_ausgeben(ausgeben);
    // Nächster bzw. voriger Kasten: kleine Kästen sind mit dem Finger schwer zu treffen.
    g.on_weiter(|um| {
        let i = mit_gen(|g| {
            let n = g.t.seite(g.hinten).kaesten.len() as i32;
            if n == 0 { -1 } else { match g.sel { Some(i) => (i as i32 + um).rem_euclid(n), None if um > 0 => 0, None => n - 1 } }
        });
        if let (Some(i), Some(w)) = (i, with_st(|s| s.w())) { w.global::<Dg>().invoke_select(i); }
    });
}
