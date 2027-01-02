//! Kategorien auf Handy und Tablet festlegen (wie `cats_*` in src/baum_ui.rs am PC). Die Liste steht in den Meta-Daten
//! des Tresors und gilt damit auf allen Geräten.

use crate::ablauf::{self, cat_name, Cat};
use crate::{edit, icons, ss, tr, trf, type_name, with_st, AppWindow, KatZeile, Kategorien};
use slint::{ComponentHandle, ModelRc, VecModel};

/// Symbole zur Auswahl (wie CAT_ICONS am PC)
const SYMBOLE: &[&str] = &[
    "label_outline", "star", "credit_card", "smartphone_outlined", "badge_outlined", "key", "wifi", "schedule", "account_balance_outlined",
    "card_membership", "health_and_safety_outlined", "flight", "home_outlined", "work_outline", "school_outlined", "shopping_bag_outlined",
    "receipt_outlined", "family_restroom_outlined", "directions_car_outlined", "loyalty_outlined", "computer_outlined", "mail_outline",
];

fn liste() -> Vec<Cat> { with_st(|s| s.vault.as_ref().map(ablauf::categories)).flatten().unwrap_or_default() }

/// Regel einer Kategorie in Worten
fn regel(c: &Cat) -> String {
    let auto = match c.auto.as_str() {
        "" => String::new(),
        "expiring" => tr("catRuleExpiring"),
        a => match a.strip_prefix("type:").and_then(|id| with_st(|s| s.vault.as_ref().map(|v| type_name(&v.type_by_id(id)))).flatten()) {
            Some(n) => trf("catRuleType", &[("type", &n)]),
            None => tr("catRuleAuto"),
        },
    };
    let tag = if c.tag.is_empty() { String::new() } else { trf("catRuleTag", &[("tag", &crate::i18n::tag_zeigen(&c.tag, crate::sprache::aktuell()))]) };
    [auto, tag].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ")
}

fn auffrischen() {
    let z: Vec<KatZeile> = liste().iter().map(|c| KatZeile { name: ss(cat_name(c)), regel: ss(regel(c)), icon: ss(icons::icon(&c.icon)), verborgen: c.hidden }).collect();
    with_st(|s| s.w().global::<Kategorien>().set_liste(ModelRc::new(VecModel::from(z))));
}

fn sichern(l: &[Cat]) {
    let r = with_st(|s| s.vault.as_mut().map(|v| { ablauf::set_categories(v, l); v.save() })).flatten().unwrap_or(Ok(()));
    edit::after_change(r, None);
    auffrischen();
}

fn zeigen() { auffrischen(); with_st(|s| s.w().set_screen(ss("kategorien"))); }

pub fn schliessen() { with_st(|s| { let w = s.w(); w.global::<Kategorien>().set_offen(-1); w.set_screen(ss(if s.vault.is_some() { "settings" } else { "unlock" })); }); }

fn formular(i: usize) {
    let l = liste();
    let c = l.get(i);
    with_st(|s| {
        let w = s.w();
        let g = w.global::<Kategorien>();
        g.set_name(ss(c.map(cat_name).unwrap_or_default()));
        g.set_tag(ss(c.map(|c| crate::i18n::tag_zeigen(&c.tag, crate::sprache::aktuell())).unwrap_or_default()));
        g.set_symbol(c.and_then(|c| SYMBOLE.iter().position(|x| *x == c.icon)).unwrap_or(0) as i32);
        g.set_vorgegeben(c.is_some_and(|c| !c.auto.is_empty()));
        g.set_offen(i.min(l.len()) as i32);
    });
}

fn speichern() {
    let Some((i, name, tag, symbol)) = with_st(|s| { let w = s.w(); let g = w.global::<Kategorien>(); let r = (g.get_offen(), g.get_name().trim().to_string(), crate::i18n::tag_speichern(g.get_tag().trim(), crate::sprache::aktuell()), g.get_symbol()); g.set_offen(-1); r }) else { return };
    let mut l = liste();
    let icon = SYMBOLE.get(symbol.max(0) as usize).copied().unwrap_or("label_outline").to_string();
    match l.get_mut(i.max(0) as usize) {
        Some(c) => {
            // Vorgegebene Namen bleiben übersetzbar, Symbole außerhalb der Auswahl erhalten, solange nichts geändert wurde.
            if name != cat_name(c) { c.name = name; }
            if symbol > 0 || SYMBOLE.contains(&c.icon.as_str()) { c.icon = icon; }
            c.tag = tag;
        }
        None => {
            if name.is_empty() && tag.is_empty() { return; }
            let name = if name.is_empty() { tag.clone() } else { name };
            let tag = if tag.is_empty() { name.clone() } else { tag };
            let id = format!("c{}", chrono::Utc::now().timestamp_millis());
            l.insert(l.len().saturating_sub(1), Cat { id, name, icon, auto: String::new(), tag, hidden: false });
        }
    }
    sichern(&l);
}

pub fn connect(w: &AppWindow) {
    let g = w.global::<Kategorien>();
    g.set_symbole(ModelRc::new(VecModel::from(SYMBOLE.iter().map(|n| ss(icons::icon(n))).collect::<Vec<_>>())));
    g.on_zeigen(zeigen);
    g.on_schliessen(schliessen);
    g.on_schieben(|i, um| {
        let mut l = liste();
        let (a, b) = (i, i + um);
        if a < 0 || b < 0 || a.max(b) as usize >= l.len() { return; }
        l.swap(a as usize, b as usize);
        sichern(&l);
    });
    g.on_blenden(|i| { let mut l = liste(); if let Some(c) = l.get_mut(i.max(0) as usize) { c.hidden = !c.hidden; sichern(&l); } });
    g.on_bearbeiten(|i| formular(i.max(0) as usize));
    g.on_neu(|| formular(usize::MAX));
    g.on_loeschen(|i| {
        with_st(|s| s.w().global::<Kategorien>().set_offen(-1));
        let mut l = liste();
        if l.get(i.max(0) as usize).is_some_and(|c| c.auto.is_empty()) { l.remove(i as usize); sichern(&l); }
    });
    g.on_speichern(speichern);
}
