//! Kartentypen auf Handy und Tablet: ansehen, ändern, kopieren, neu anlegen (wie `te_*` in src/main.rs am PC).
//! Eigene und geänderte Typen stehen in den Meta-Daten des Tresors und gelten damit auf allen Geräten.

use crate::edit::{self, ConfirmAct};
use crate::types::{self, CardType, FieldDef};
use crate::{ablauf, field_label, group_label, option_label, ss, sym, t_or, tr, trf, type_name, with_st, AppWindow, TypFeld, TypZeile, Typen};
use serde_json::{Value, json};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::cell::RefCell;

/// Symbole zur Auswahl (wie TYPE_ICONS am PC)
const SYMBOLE: [&str; 16] = ["credit_card", "account_balance", "badge", "card_membership", "health_and_safety", "key", "wifi", "sticky_note_2",
    "shopping_bag", "directions_car", "flight", "home", "school", "work", "local_library", "redeem"];

/// Offener Kartentyp
#[derive(Clone)]
struct Te { id: Option<String>, name: String, icon: String, karte: bool, zahlkarte: bool, design: Option<String>, felder: Vec<FieldDef>,
            tag: String, warn: Option<i64>, gruppen: Vec<String>, aus_eintrag: bool, offen: Option<usize> }

/// Zeile der Liste: Gruppe (Platz in `gruppen`) oder Feld (Platz in `felder`)
#[derive(Clone, Copy, PartialEq)]
enum Zeile { Gruppe(usize), Feld(usize) }

thread_local! {
    static TE: RefCell<Option<Te>> = const { RefCell::new(None) };
    /// Zuletzt getippt: Zeile, Auswahlliste (sonst Name), Text
    static TIPP: RefCell<Option<(usize, bool, String)>> = const { RefCell::new(None) };
    /// Der offene Typ kam aus der Detailansicht eines Eintrags.
    static DETAIL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Stand beim Öffnen; `None` nach einem wieder aufgenommenen Entwurf (gilt immer als geändert)
    static AUSGANG: RefCell<Option<Value>> = const { RefCell::new(None) };
}

fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> { ModelRc::new(VecModel::from(v)) }
fn smodel(v: Vec<String>) -> ModelRc<SharedString> { model(v.into_iter().map(ss).collect()) }

pub fn vergessen() { TE.with(|t| *t.borrow_mut() = None); DETAIL.set(false); }

impl Te {
    fn von(t: &CardType, kopie: bool) -> Te {
        Te { id: (!kopie).then(|| t.id.clone()), name: if kopie { trf("copyOf", &[("name", &type_name(t))]) } else { type_name(t) }, icon: t.icon.clone(), karte: t.show_as_card,
             zahlkarte: t.is_payment_card, design: t.default_design_id.clone(), felder: t.fields.clone(), tag: t.new_tag.clone().unwrap_or_default(),
             warn: t.warn_days, gruppen: types::group_order(&t.fields), aus_eintrag: false, offen: None }
    }

    fn zeilen(&mut self) -> Vec<Zeile> {
        for g in types::group_order(&self.felder) { if !self.gruppen.contains(&g) { self.gruppen.push(g); } }
        let mut v = vec![];
        for (gi, g) in self.gruppen.iter().enumerate() {
            v.push(Zeile::Gruppe(gi));
            v.extend(self.felder.iter().enumerate().filter(|(_, f)| f.group == *g).map(|(i, _)| Zeile::Feld(i)));
        }
        v
    }

    fn feld(&mut self, zeile: usize) -> Option<&mut FieldDef> {
        let Some(Zeile::Feld(i)) = self.zeilen().get(zeile).copied() else { return None };
        self.felder.get_mut(i)
    }

    /// Feld eine Zeile hoch (-1) oder herunter (+1); über einen Gruppenkopf hinweg wechselt es die Gruppe.
    fn schieben(&mut self, zeile: usize, um: i32) {
        let mut z = self.zeilen();
        let nach = zeile as i32 + um;
        if !matches!(z.get(zeile), Some(Zeile::Feld(_))) || nach < 1 || nach as usize >= z.len() { return; }
        z.swap(zeile, nach as usize);
        let mut gruppe = String::new();
        let mut neu = vec![];
        for r in &z {
            match *r {
                Zeile::Gruppe(g) => gruppe = self.gruppen[g].clone(),
                Zeile::Feld(i) => { let mut f = self.felder[i].clone(); f.group = gruppe.clone(); neu.push(f); }
            }
        }
        self.felder = neu;
        self.offen = Some(nach as usize);
    }
}

// ---- Liste ---------------------------------------------------------------------------------------

fn zeigen() {
    with_st(|s| {
        let Some(v) = s.vault.as_ref() else { return };
        let alle = v.types();
        let zeile = |t: &CardType| TypZeile { id: ss(&t.id), name: ss(type_name(t)), icon: ss(sym(&t.icon)),
            sub: ss(trf("fieldCount", &[("count", &t.fields.len().to_string())])), kopf: ss("") };
        let kopf = |k: &str| TypZeile { id: ss(""), name: ss(""), icon: ss(""), sub: ss(""), kopf: ss(tr(k)) };
        let eigene: Vec<TypZeile> = alle.iter().filter(|t| !t.built_in).map(zeile).collect();
        let mut l = vec![kopf(if eigene.is_empty() { "typesNoCustom" } else { "typesCustom" })];
        l.extend(eigene);
        l.push(kopf("typesBuiltIn"));
        l.extend(alle.iter().filter(|t| t.built_in).map(zeile));
        let w = s.w();
        w.global::<Typen>().set_liste(model(l));
        w.set_screen(ss("types"));
    });
}

// ---- Entwurf beim Sperren (entwurf_handy.rs) -----------------------------------------------------

/// Offener Kartentyp mit allem Getippten; `offen` (aufgeklapptes Feld) ist keine Eingabe.
fn stand(w: &AppWindow) -> Option<Value> {
    let mut te = TE.with(|t| t.borrow().clone())?;
    let tipp = TIPP.with(|x| x.borrow().clone());
    tipp_uebernehmen(&mut te, tipp);
    let g = w.global::<Typen>();
    Some(json!({"id": te.id, "name": g.get_name().as_str(), "symbol": te.icon, "karte": te.karte, "zahlkarte": te.zahlkarte, "design": te.design,
        "felder": te.felder.iter().map(FieldDef::to_json).collect::<Vec<_>>(), "tag": crate::i18n::tag_speichern(g.get_tag().trim(), crate::sprache::aktuell()),
        "warn": te.warn, "gruppen": te.gruppen, "ausEintrag": te.aus_eintrag, "neuesFeld": g.get_neues_feld().as_str()}))
}

/// Nicht gespeicherte Änderungen am offenen Kartentyp und sein Name; `None` = geschlossen oder unverändert.
pub fn entwurf(w: &AppWindow) -> Option<(Value, String)> {
    let j = stand(w)?;
    if AUSGANG.with(|a| a.borrow().as_ref() == Some(&j)) { return None; }
    let name = j["name"].as_str().unwrap_or("").to_string();
    Some((j, name))
}

/// Kartentyp mit dem Stand vor dem Sperren wieder öffnen.
pub fn fortsetzen(j: &Value) {
    let text = |k: &str| j[k].as_str().map(String::from);
    let an = |k: &str| j[k].as_bool().unwrap_or(false);
    let te = Te { id: text("id"), name: text("name").unwrap_or_default(), icon: text("symbol").unwrap_or_else(|| "credit_card".into()), karte: an("karte"), zahlkarte: an("zahlkarte"),
                  design: text("design"), felder: j["felder"].as_array().into_iter().flatten().filter_map(FieldDef::from_json).collect(), tag: text("tag").unwrap_or_default(),
                  warn: j["warn"].as_i64(), gruppen: j["gruppen"].as_array().into_iter().flatten().filter_map(|g| g.as_str().map(String::from)).collect(),
                  aus_eintrag: an("ausEintrag"), offen: None };
    let titel = if te.id.is_some() { "editType" } else { "newType" };
    DETAIL.set(false);
    oeffnen(te, titel, 0);
    with_st(|s| s.w().global::<Typen>().set_neues_feld(ss(text("neuesFeld").unwrap_or_default())));
    AUSGANG.with(|a| *a.borrow_mut() = None);
}

pub fn schliessen() { with_st(|s| s.w().set_screen(ss(if s.vault.is_some() { "settings" } else { "unlock" }))); }

// ---- Bearbeiten ----------------------------------------------------------------------------------

fn typ_von(id: &str) -> Option<CardType> { with_st(|s| s.vault.as_ref().map(|v| v.type_by_id(id))).flatten() }

fn oeffnen(te: Te, titel: &str, vorlage: i32) {
    TIPP.with(|x| *x.borrow_mut() = None);
    TE.with(|t| *t.borrow_mut() = Some(te));
    with_st(|s| {
        let Some(v) = s.vault.as_ref() else { return };
        let w = s.w();
        let g = w.global::<Typen>();
        g.set_titel(ss(tr(titel)));
        g.set_fehler(ss(""));
        g.set_neues_feld(ss(""));
        g.set_vorlagen(smodel(std::iter::once(tr("none")).chain(v.types().iter().map(type_name)).collect()));
        g.set_vorlage(vorlage);
        g.set_symbole(smodel(SYMBOLE.iter().map(|n| t_or(&format!("icon_{n}"), n)).collect()));
        g.set_arten(smodel(types::KIND_MENU.iter().map(|(_, k)| tr(&format!("fieldKind_{k}"))).collect()));
        TE.with(|t| { let t = t.borrow(); let te = t.as_ref().unwrap(); g.set_name(ss(&te.name)); g.set_tag(ss(crate::i18n::tag_zeigen(&te.tag, crate::sprache::aktuell()))); });
        w.set_screen(ss("type"));
    });
    auffrischen();
    let jetzt = with_st(|s| stand(&s.w())).flatten();
    AUSGANG.with(|a| *a.borrow_mut() = jetzt);
}

/// Bezeichnung einer Feldart; KeePass-Standardfelder heißen nach ihrer Rolle.
fn art_name(kind: &str, key: &str) -> String {
    match key { "UserName" => tr("fieldKind_username"), "URL" => tr("fieldKind_url"), _ => t_or(&format!("fieldKind_{kind}"), kind) }
}

fn auffrischen() {
    with_st(|s| TE.with(|t| {
        let w = s.w();
        let mut t = t.borrow_mut();
        let (Some(te), Some(v)) = (t.as_mut(), s.vault.as_mut()) else { return };
        let z = te.zeilen();
        let felder: Vec<TypFeld> = z.iter().enumerate().map(|(i, r)| match *r {
            Zeile::Gruppe(g) => TypFeld { gruppe: true, feld: -1, name: ss(group_label(&te.gruppen[g])), art: -1, ..Default::default() },
            Zeile::Feld(fi) => {
                let f = &te.felder[fi];
                let liste = matches!(f.kind.as_str(), "select" | "select_free");
                TypFeld { gruppe: false, feld: fi as i32, name: ss(field_label(f)), art: types::KIND_MENU.iter().position(|(_, k)| *k == f.kind).map_or(-1, |p| p as i32),
                          art_name: ss(art_name(&f.kind, &f.key)), karte: f.show_on_card, kopie: f.copy_below(), liste,
                          eintraege: ss(f.options.iter().map(|o| option_label(f, o)).collect::<Vec<_>>().join(", ")), erstes: i <= 1, letztes: i + 1 >= z.len() }
            }
        }).collect();
        let g = w.global::<Typen>();
        g.set_felder(model(felder));
        g.set_offen(te.offen.map_or(-1, |o| o as i32));
        g.set_zeichen(ss(sym(&te.icon)));
        g.set_symbol(SYMBOLE.iter().position(|n| *n == te.icon).map_or(-1, |i| i as i32));
        g.set_als_karte(te.karte);
        // Vorwarnzeit: „wie Einstellung (…)“ oder eigene
        let art = te.id.as_deref().map_or(3, |id| ablauf::warn_kind(&v.type_by_id(id), None));
        let mut zeiten = vec![trf("warnAsSetting", &[("time", &ablauf::warn_label(s.cfg.warn_days[art]))])];
        zeiten.extend(ablauf::WARN_DAYS.iter().map(|d| ablauf::warn_label(*d)));
        g.set_warnzeiten(smodel(zeiten));
        g.set_warnzeit(te.warn.and_then(|d| ablauf::WARN_DAYS.iter().position(|x| *x == d)).map_or(0, |p| p as i32 + 1));
        let eingebaut = te.id.as_deref().is_some_and(|id| types::builtin_type(id).is_some());
        let loeschbar = te.id.as_deref().is_some_and(|id| !eingebaut || v.has_type_override(id));
        g.set_loeschen_text(ss(if !loeschbar { String::new() } else { tr(if eingebaut { "typeReset" } else { "deleteType" }) }));
        g.set_info(ss(match te.id.as_deref() {
            Some(id) => { let n = v.entries().0.iter().filter(|e| e.type_id == id).count(); trf("typeAppliesTo", &[("n", &n.to_string()), ("type", &te.name)]) }
            None => String::new(),
        }));
    }));
}

/// Offenen Typ ändern und neu zeigen.
fn aendern(f: impl FnOnce(&mut Te)) {
    TE.with(|t| { if let Some(te) = t.borrow_mut().as_mut() { getipptes(te); f(te); } });
    auffrischen();
}

fn fehler(k: &str) { with_st(|s| s.w().global::<Typen>().set_fehler(ss(if k.is_empty() { String::new() } else { tr(k) }))); }

fn vorlage(i: usize) {
    let q = with_st(|s| s.vault.as_ref().and_then(|v| v.types().get(i.wrapping_sub(1)).cloned())).flatten();
    aendern(|te| match q {
        None => te.felder.clear(),
        Some(t) => { let neu = Te::von(&t, true); *te = Te { id: te.id.take(), name: std::mem::take(&mut te.name), tag: std::mem::take(&mut te.tag), warn: te.warn, aus_eintrag: te.aus_eintrag, ..neu }; }
    });
    with_st(|s| s.w().global::<Typen>().set_vorlage(i as i32));
}

/// Name eines Felds oder einer Gruppe übernehmen.
fn name_setzen(te: &mut Te, zeile: usize, text: &str) {
    let text = text.trim().to_string();
    if text.is_empty() { return; }
    match te.zeilen().get(zeile).copied() {
        Some(Zeile::Gruppe(g)) => {
            let alt = te.gruppen[g].clone();
            if group_label(&alt) == text { return; }
            for f in te.felder.iter_mut().filter(|f| f.group == alt) { f.group = text.clone(); }
            te.gruppen[g] = text;
        }
        Some(Zeile::Feld(i)) => {
            let f = &mut te.felder[i];
            if field_label(f) != text { f.custom_label = Some(text); f.label_key = None; }
        }
        None => {}
    }
}

/// Einträge einer Auswahlliste, wie angezeigt (übersetzt), auf die gespeicherten Werte abbilden.
fn eintraege_setzen(te: &mut Te, zeile: usize, text: &str) {
    let Some(f) = te.feld(zeile) else { return };
    f.options = types::parse_options(text).into_iter().map(|o| {
        f.options.iter().find(|x| x.eq_ignore_ascii_case(&o) || option_label(f, x).eq_ignore_ascii_case(&o)).cloned().unwrap_or(o)
    }).collect();
}

/// Getippter, noch nicht bestätigter Text: Ein Tipp auf „Speichern“ nimmt dem Eingabefeld den Fokus nicht.
fn tippen(zeile: usize, liste: bool, text: &str) { TIPP.with(|x| *x.borrow_mut() = Some((zeile, liste, text.to_string()))); }

fn getipptes(te: &mut Te) {
    let tipp = TIPP.with(|x| x.borrow_mut().take());
    tipp_uebernehmen(te, tipp);
}

fn tipp_uebernehmen(te: &mut Te, tipp: Option<(usize, bool, String)>) {
    match tipp {
        Some((z, false, t)) => name_setzen(te, z, &t),
        Some((z, true, t)) => eintraege_setzen(te, z, &t),
        None => {}
    }
}

fn umbenennen(zeile: usize, text: &str) { tippen(zeile, false, text); aendern(|_| {}); }

fn eintraege(zeile: usize, text: &str) { tippen(zeile, true, text); aendern(|_| {}); }

fn art(zeile: usize, k: usize) {
    let Some((_, kind)) = types::KIND_MENU.get(k) else { return };
    aendern(|te| if let Some(f) = te.feld(zeile) {
        f.kind = kind.to_string();
        if matches!(*kind, "password" | "secret") { f.protected = true; }
    });
}

/// Neues Feld anhängen; `false`, wenn der Name fehlt oder vergeben ist.
fn feld_neu(name: &str) -> bool {
    let name = name.trim().to_string();
    let vergeben = TE.with(|t| t.borrow().as_ref().is_some_and(|te| te.felder.iter().any(|f| f.key.eq_ignore_ascii_case(&name))))
        || types::INTERNAL_KEYS.iter().any(|k| k.eq_ignore_ascii_case(&name));
    if name.is_empty() || vergeben { fehler(if vergeben { "fieldNameTaken" } else { "fieldRequired" }); return false; }
    fehler("");
    aendern(|te| {
        te.zeilen();
        let mut f = FieldDef::custom(&name, "text");
        f.custom_label = Some(name);
        f.group = te.gruppen.last().cloned().unwrap_or_else(|| "other".into());
        te.felder.push(f);
        // Neues Feld gleich aufgeklappt zeigen (Art, „Auf Karte“)
        te.offen = Some(te.zeilen().len() - 1);
    });
    with_st(|s| s.w().global::<Typen>().set_neues_feld(ss("")));
    true
}

fn gruppe_neu() {
    let basis = tr("newGroup");
    aendern(|te| {
        te.zeilen();
        let name = (1..).map(|n| if n == 1 { basis.clone() } else { format!("{basis} {n}") }).find(|n| !te.gruppen.contains(n)).unwrap();
        te.gruppen.push(name);
    });
}

fn speichern() {
    // Ein eingetippter, noch nicht hinzugefügter Feldname gehört mit zum Typ.
    let neu = with_st(|s| s.w().global::<Typen>().get_neues_feld().trim().to_string()).unwrap_or_default();
    if !neu.is_empty() && !feld_neu(&neu) { return; }
    aendern(|_| {});
    let Some((name, tag)) = with_st(|s| { let w = s.w(); let g = w.global::<Typen>(); (g.get_name().trim().to_string(), crate::i18n::tag_speichern(g.get_tag().trim(), crate::sprache::aktuell())) }) else { return };
    if name.is_empty() { fehler("fieldRequired"); return; }
    if TE.with(|t| t.borrow().as_ref().is_some_and(|te| te.felder.iter().any(|f| f.kind == "select" && f.options.is_empty()))) { fehler("optionsRequired"); return; }
    let Some(te) = TE.with(|t| t.borrow().clone()) else { return };
    let id = te.id.clone().unwrap_or_else(|| { let mut b = [0u8; 16]; let _ = getrandom::fill(&mut b); format!("custom.{}", b.iter().map(|x| format!("{x:02x}")).collect::<String>()) });
    // Eingebauter Typ: Kennung bleibt, unveränderter Name bleibt übersetzbar.
    let orig = types::builtin_type(&id);
    let (name_key, custom_name) = match orig { Some(b) if type_name(b) == name => (b.name_key.clone(), None), _ => (None, Some(name)) };
    let t = CardType { id: id.clone(), name_key, custom_name, icon: te.icon, built_in: orig.is_some(), is_payment_card: te.zahlkarte, show_as_card: te.karte,
                       default_design_id: te.design, fields: te.felder, new_tag: Some(tag).filter(|t| !t.is_empty()), warn_days: te.warn };
    let r = with_st(|s| s.vault.as_mut().map(|v| v.save_type(t))).flatten().unwrap_or(Ok(()));
    // Nicht gespeichert: Der Typ-Editor bleibt mit allen Eingaben offen (wie am PC).
    if let Err(e) = &r { with_st(|s| s.w().global::<Typen>().set_fehler(ss(trf("saveFailed", &[("error", &e.to_string())])))); return; }
    TE.with(|t| *t.borrow_mut() = None);
    edit::after_change(r, None);
    if te.aus_eintrag {
        // Der Eintrag im Editor bekommt den neuen Typ, seine Zusatzfelder sind jetzt Typfelder.
        with_st(|s| {
            if let Some(ed) = s.ed.as_mut() { ed.work.type_id = id; ed.custom.clear(); ed.dirty = true; }
            s.w().set_screen(ss("editor"));
        });
        edit::typ_uebernommen();
    } else { crate::entwurf_handy::erledigt(); fertig(); }
}

/// Typ des gezeigten Eintrags bearbeiten; danach geht es zurück zum Eintrag.
pub fn aus_detail(id: &str) {
    if let Some(t) = typ_von(id) { oeffnen(Te::von(&t, false), "editType", 0); DETAIL.set(true); }
}

/// Zurück zur Liste der Typen bzw. zum Eintrag, von dem aus der Typ geöffnet wurde.
fn fertig() {
    if !DETAIL.replace(false) { zeigen(); return; }
    let Some(u) = with_st(|s| s.detail.as_ref().map(|d| d.uuid.clone())).flatten() else { zeigen(); return };
    crate::open_uuid(&u);
}

pub fn abbrechen() {
    let Some(te) = TE.with(|t| t.borrow_mut().take()) else { schliessen(); return };
    if te.aus_eintrag { with_st(|s| s.w().set_screen(ss("editor"))); } else { crate::entwurf_handy::erledigt(); fertig(); }
}

fn loeschen() {
    let Some(id) = TE.with(|t| t.borrow().as_ref().and_then(|te| te.id.clone())) else { return };
    let Some(name) = typ_von(&id).map(|t| type_name(&t)) else { return };
    if types::builtin_type(&id).is_some() {
        edit::ask(tr("typeReset"), trf("typeResetConfirm", &[("name", &name)]), tr("typeReset"), true, ConfirmAct::TypLoeschen(id));
        return;
    }
    let n = with_st(|s| s.vault.as_mut().map(|v| { let (a, b) = v.entries(); a.iter().chain(&b).filter(|e| e.type_id == id).count() })).flatten().unwrap_or(0);
    if n > 0 { with_st(|s| s.w().global::<Typen>().set_fehler(ss(trf("typeInUse", &[("count", &n.to_string())])))); return; }
    edit::ask(tr("deleteType"), trf("deleteTypeConfirm", &[("name", &name)]), tr("delete"), true, ConfirmAct::TypLoeschen(id));
}

/// Nach der Rückfrage: eigenen Typ löschen bzw. eingebauten auf die Vorgabe zurücksetzen.
pub fn loeschen_bestaetigt(id: &str) {
    let r = with_st(|s| s.vault.as_mut().map(|v| v.delete_type(id))).flatten().unwrap_or(Ok(()));
    if edit::after_change(r, None) { TE.with(|t| *t.borrow_mut() = None); crate::entwurf_handy::erledigt(); fertig(); }
}

/// „Als eigenen Kartentyp speichern“: Felder und Gestaltung des Eintrags übernehmen.
fn aus_eintrag() {
    let te = with_st(|s| {
        let t = edit::ed_type(s);
        let titel = s.w().get_ed_entry_title().trim().to_string();
        let ed = s.ed.as_ref()?;
        let mut te = Te::von(&t, true);
        for f in &ed.custom { if !te.felder.iter().any(|x| x.key == f.key) { let mut f = f.clone(); f.show_on_card = true; te.felder.push(f); } }
        if t.id == "general_card" {
            let (off, _) = types::general_layout(ed.work.get(types::F_LAYOUT));
            for f in te.felder.iter_mut().filter(|f| off.contains(&f.key)) { f.show_on_card = false; }
        }
        if !titel.is_empty() { te.name = titel; }
        te.karte = true;
        te.design = ed.work.design.as_ref().map(|d| d.id.clone()).or(te.design);
        te.aus_eintrag = true;
        Some(te)
    }).flatten();
    if let Some(te) = te { oeffnen(te, "newType", 0); }
}

pub fn connect(w: &AppWindow) {
    let g = w.global::<Typen>();
    let z = |i: i32| i.max(0) as usize;
    g.on_zeigen(zeigen);
    g.on_schliessen(schliessen);
    g.on_neu(|| oeffnen(Te { id: None, name: String::new(), icon: "credit_card".into(), karte: true, zahlkarte: false, design: None, felder: vec![], tag: String::new(), warn: None,
                             gruppen: vec!["card".into(), "other".into()], aus_eintrag: false, offen: None }, "newType", 0));
    g.on_oeffnen(|id| if let Some(t) = typ_von(&id) { oeffnen(Te::von(&t, false), "editType", 0); });
    g.on_kopieren(|id| {
        let Some(t) = typ_von(&id) else { return };
        let i = with_st(|s| s.vault.as_ref().and_then(|v| v.types().iter().position(|x| x.id == t.id))).flatten().map_or(0, |p| p as i32 + 1);
        oeffnen(Te::von(&t, true), "newType", i);
    });
    g.on_aus_eintrag(aus_eintrag);
    g.on_symbol_gewaehlt(move |i| aendern(|te| if let Some(n) = SYMBOLE.get(z(i)) { te.icon = n.to_string(); }));
    g.on_warnzeit_gewaehlt(move |i| aendern(|te| te.warn = if i <= 0 { None } else { ablauf::WARN_DAYS.get(z(i) - 1).copied() }));
    g.on_karte_geschaltet(|an| aendern(|te| te.karte = an));
    g.on_vorlage_gewaehlt(move |i| vorlage(z(i)));
    g.on_zeile_oeffnen(move |i| aendern(|te| te.offen = if te.offen == Some(z(i)) { None } else { Some(z(i)) }));
    g.on_umbenennen(move |i, t| umbenennen(z(i), &t));
    g.on_art_gewaehlt(move |i, k| art(z(i), z(k)));
    g.on_haken(move |i, was, an| aendern(|te| if let Some(f) = te.feld(z(i)) { match was.as_str() { "card" => f.show_on_card = an, _ => f.copy = Some(an) } }));
    g.on_eintraege(move |i, t| eintraege(z(i), &t));
    g.on_schieben(move |i, um| aendern(|te| te.schieben(z(i), um)));
    g.on_entfernen(move |i| aendern(|te| if let Some(Zeile::Feld(f)) = te.zeilen().get(z(i)).copied() { te.felder.remove(f); te.offen = None; }));
    g.on_feld_neu(|t| { feld_neu(&t); });
    g.on_getippt(move |i, liste, t| tippen(z(i), liste, &t));
    g.on_gruppe_neu(gruppe_neu);
    g.on_speichern(speichern);
    g.on_loeschen(loeschen);
    g.on_abbrechen(abbrechen);
}
