//! Bearbeiten auf dem Handy: Editor (wie open_editor/ed_* in der PC-App), Typauswahl, Favorit, Papierkorb,
//! Ordner, Verschieben, Rückfragen, Auswahllisten, Passwortgenerator, Hauptpasswort und Tresorname.
//! Jede Änderung wird sofort in die KDBX gespeichert; danach verteilt der Abgleich den neuen Stand.

use crate::*;
use crate::design::{CardDesign, TextStyleKind};
use crate::types::{CardType, FieldDef, EXTRA_FIELDS_KEY, FIELD_GROUPS, INTERNAL_KEYS};
use crate::vault::{Entry, VaultError};
use slint::ModelRc;

/// Feldarten für eigene Felder (wie CUSTOM_KINDS am PC).
const CUSTOM_KINDS: [&str; 13] = ["text", "multiline", "number", "secret", "password", "phone", "email", "url", "iban", "expiry", "date", "boolean", "pan"];
/// Ordnersymbole (Material-Namen aus src/icons.rs); gespeichert als „sym:<Name>“.
const FOLDER_SYMBOLS: [&str; 35] = ["folder_outlined", "folder_special_outlined", "credit_card", "account_balance", "savings_outlined", "payments_outlined",
    "euro_outlined", "attach_money_outlined", "shopping_bag_outlined", "local_grocery_store_outlined", "storefront_outlined", "receipt_outlined",
    "home_outlined", "apartment_outlined", "work_outline", "school_outlined", "health_and_safety_outlined", "medical_services_outlined",
    "local_hospital_outlined", "family_restroom_outlined", "pets_outlined", "flight", "train_outlined", "directions_car_outlined",
    "directions_bus_outlined", "beach_access_outlined", "restaurant_outlined", "sports_esports_outlined", "card_giftcard_outlined",
    "loyalty_outlined", "public_outlined", "wifi", "key", "shield_outlined", "star"];
const MIN_PW: usize = 8;

fn tr(k: &str) -> String { i18n::tr(k, 0) }
fn trf(k: &str, a: &[(&str, &str)]) -> String { i18n::trf(k, 0, a) }
fn t_or(k: &str, fallback: &str) -> String { if i18n::has(k) { tr(k) } else { fallback.to_string() } }
fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> { ModelRc::new(VecModel::from(v)) }
fn smodel(v: Vec<String>) -> ModelRc<SharedString> { model(v.into_iter().map(SharedString::from).collect()) }

pub fn type_name(t: &CardType) -> String {
    if let Some(k) = t.name_key.as_deref().filter(|k| i18n::has(k)) { return tr(k); }
    if let Some(c) = t.custom_name.as_deref().filter(|c| !c.trim().is_empty()) { return c.to_string(); }
    t.id.clone()
}

fn network_label(id: &str) -> String { t_or(&format!("network_{id}"), id) }

fn untitled(t: &str) -> String { if t.is_empty() { tr("untitled") } else { t.to_string() } }

// ---- Zustand -----------------------------------------------------------------------------------

pub enum EdRow { Field(FieldDef, bool), Bank, Design, Add }

pub struct Ed {
    is_new: bool,
    work: Entry,
    title: String,
    custom: Vec<FieldDef>,
    bank: Option<String>,
    bank_manual: bool,
    network_manual: bool,
    dirty: bool,
    back: bool,
    more: bool,
    revealed: HashSet<String>,
    rows: Vec<EdRow>,
    /// Kennungen der Vorlagen im Streifen (für die Markierung der gewählten)
    tpl: Vec<String>,
    gen_target: Option<usize>,
    folder_ids: Vec<String>,
}

pub enum ConfirmAct { Discard, DeleteForever(String), EmptyTrash, Dissolve(String) }

pub enum PickTarget { EdBank, FolderBank, Move(String) }

pub struct PickAct { target: PickTarget, all: Vec<(String, String)>, shown: Vec<usize> }

pub struct FolderEd { uuid: Option<String>, icon: String, icon_png: Option<Vec<u8>>, parents: Vec<String> }

/// Beim Sperren: alles Bearbeitete verwerfen und aus der Oberfläche nehmen.
pub fn reset(s: &mut St) {
    s.ed = None;
    s.confirm = None;
    s.pick = None;
    s.fe = None;
    s.trash.clear();
    s.ed_gen += 1;
    s.tpl_model.set_vec(vec![]);
    let w = s.w();
    w.set_ed_fields(model(vec![]));
    w.set_ed_preview(Image::default());
    w.set_ed_entry_title(ss(""));
    w.set_gen_open(false);
    w.set_af_open(false);
    w.set_pick_open(false);
    w.set_confirm_open(false);
    w.set_l_menu(false);
    w.set_trash_items(model(vec![]));
}

/// Nach jeder Änderung: Fehler melden, Liste neu aufbauen, Abgleich anstoßen.
fn after_change(r: Result<(), VaultError>, ok_msg: Option<String>) -> bool {
    let ok = r.is_ok();
    match r {
        Err(e) => flash(trf("saveFailed", &[("error", &e.to_string())])),
        Ok(()) => { if let Some(m) = ok_msg { flash(m); } }
    }
    reload_list();
    if ok { sync_android::push(true); }
    ok
}

/// Lebenden Eintrag aus dem geöffneten Tresor holen.
fn entry(uuid: &str) -> Option<Entry> {
    with_st(|s| s.vault.as_mut().and_then(|v| v.entries().0.into_iter().find(|e| e.uuid == uuid))).flatten()
}

fn detail_uuid() -> Option<String> { with_st(|s| s.detail.as_ref().map(|d| d.uuid.clone())).flatten() }

// ---- Rückfragen und Auswahllisten ---------------------------------------------------------------

fn ask(title: String, text: String, label: String, danger: bool, act: ConfirmAct) {
    with_st(|s| {
        let w = s.w();
        w.set_confirm_title(ss(title));
        w.set_confirm_text(ss(text));
        w.set_confirm_label(ss(label));
        w.set_confirm_danger(danger);
        w.set_confirm_open(true);
        s.confirm = Some(act);
    });
}

pub fn confirm_result(ok: bool) {
    let Some(act) = with_st(|s| { s.w().set_confirm_open(false); s.confirm.take() }).flatten() else { return };
    if !ok { return; }
    match act {
        ConfirmAct::Discard => close_editor(),
        ConfirmAct::DeleteForever(uuid) => {
            let r = with_st(|s| s.vault.as_mut().map(|v| v.delete_permanently(&uuid))).flatten().unwrap_or(Ok(()));
            after_change(r, None);
            refresh_trash();
        }
        ConfirmAct::EmptyTrash => {
            let r = with_st(|s| s.vault.as_mut().map(|v| v.empty_trash())).flatten().unwrap_or(Ok(()));
            after_change(r, Some("Der Papierkorb ist leer.".into()));
            refresh_trash();
        }
        ConfirmAct::Dissolve(uuid) => {
            let r = with_st(|s| s.vault.as_mut().map(|v| v.delete_folder(&uuid))).flatten().unwrap_or(Ok(()));
            with_st(|s| { s.fe = None; s.expanded.remove(&uuid); s.w().set_screen(ss("list")); });
            after_change(r, Some("Ordner aufgelöst; der Inhalt liegt jetzt eine Ebene höher.".into()));
        }
    }
}

fn open_pick(title: &str, target: PickTarget, all: Vec<(String, String)>, selected: Option<&str>, filterable: bool) {
    with_st(|s| {
        let w = s.w();
        let shown: Vec<usize> = (0..all.len()).collect();
        w.set_pick_title(ss(title));
        w.set_pick_items(smodel(all.iter().map(|(_, l)| l.clone()).collect()));
        w.set_pick_selected(selected.and_then(|sel| all.iter().position(|(id, _)| id == sel)).map_or(-1, |i| i as i32));
        w.set_pick_filterable(filterable);
        w.set_pick_filter(ss(""));
        w.set_pick_open(true);
        s.pick = Some(PickAct { target, all, shown });
    });
}

fn pick_filter(q: &str) {
    with_st(|s| {
        let Some(p) = s.pick.as_mut() else { return };
        let q = q.trim().to_lowercase();
        p.shown = (0..p.all.len()).filter(|&i| q.is_empty() || p.all[i].1.to_lowercase().contains(&q)).collect();
        let labels: Vec<String> = p.shown.iter().map(|&i| p.all[i].1.clone()).collect();
        let w = s.w();
        w.set_pick_items(smodel(labels));
        w.set_pick_selected(-1);
    });
}

fn pick_chosen(i: usize) {
    let Some((target, id)) = with_st(|s| {
        s.w().set_pick_open(false);
        let p = s.pick.take()?;
        let k = *p.shown.get(i)?;
        Some((p.target, p.all[k].0.clone()))
    }).flatten() else { return };
    match target {
        PickTarget::EdBank => ed_bank_chosen(if id.is_empty() { None } else { Some(id) }),
        PickTarget::FolderBank => fe_bank_chosen(&id),
        PickTarget::Move(uuid) => {
            let r = with_st(|s| s.vault.as_mut().map(|v| v.move_entry(&uuid, &id))).flatten().unwrap_or(Ok(()));
            // Ziel samt übergeordneten Ordnern aufklappen, damit man die Karte dort sieht
            with_st(|s| {
                let mut cur = id.clone();
                while !cur.is_empty() {
                    s.expanded.insert(cur.clone());
                    cur = s.folders.iter().find(|f| f.uuid == cur).map(|f| f.parent.clone()).unwrap_or_default();
                }
            });
            let label = with_st(|s| if id.is_empty() { "oberste Ebene".to_string() } else { folder_path(&s.folders, &id) }).unwrap_or_default();
            after_change(r, Some(format!("Verschoben nach „{label}“.")));
        }
    }
}

/// Bankliste: („“, „Keine Bank“) und alle Banken nach Namen.
fn bank_list(none_label: &str) -> Vec<(String, String)> {
    let mut v = vec![(String::new(), none_label.to_string())];
    let mut banks: Vec<(String, String)> = with_st(|s| s.tpl.banks.iter().map(|b| (b.id.clone(), b.name.clone())).collect()).unwrap_or_default();
    banks.sort_by_key(|b| b.1.to_lowercase());
    v.extend(banks);
    v
}

/// Ordnerauswahl: („“, „Ohne Ordner“) und alle Ordner mit Pfad; `skip` nimmt einen Ordner samt Unterordnern aus.
fn folder_choices(s: &St, top: &str, skip: Option<&str>) -> Vec<(String, String)> {
    let mut v = vec![(String::new(), top.to_string())];
    for f in &s.folders {
        if let Some(x) = skip { if f.uuid == x || s.is_below(&f.uuid, x) { continue; } }
        v.push((f.uuid.clone(), folder_path(&s.folders, &f.uuid)));
    }
    v
}

// ---- Detailansicht: Favorit, Bearbeiten, Verschieben, Papierkorb --------------------------------

fn d_favorite() {
    let Some(uuid) = detail_uuid() else { return };
    let Some(mut e) = entry(&uuid) else { return };
    e.favorite = !e.favorite;
    let fav = e.favorite;
    let r = with_st(|s| s.vault.as_mut().map(|v| v.upsert(&e))).flatten().unwrap_or(Ok(()));
    after_change(r, Some(if fav { "Als Favorit markiert.".into() } else { "Nicht mehr Favorit.".into() }));
}

fn d_edit() {
    let Some(uuid) = detail_uuid() else { return };
    let Some(e) = entry(&uuid) else { return };
    open_editor(e, false);
}

fn d_move() {
    let Some(uuid) = detail_uuid() else { return };
    let Some(cur) = entry(&uuid).map(|e| e.folder) else { return };
    let all = with_st(|s| folder_choices(s, "Ohne Ordner (oberste Ebene)", None)).unwrap_or_default();
    open_pick("Verschieben nach …", PickTarget::Move(uuid), all, Some(&cur), false);
}

fn d_trash() {
    let Some(uuid) = detail_uuid() else { return };
    let Some(e) = entry(&uuid) else { return };
    let r = with_st(|s| { let r = s.vault.as_mut().map(|v| v.move_to_trash(&uuid)); s.close_detail(); r }).flatten().unwrap_or(Ok(()));
    after_change(r, Some(trf("movedToTrash", &[("title", &untitled(&e.title))])));
}

// ---- Papierkorb --------------------------------------------------------------------------------

fn open_trash() {
    refresh_trash();
    with_st(|s| s.w().set_screen(ss("trash")));
}

pub fn refresh_trash() {
    with_st(|s| {
        let Some(v) = s.vault.as_mut() else { return };
        let (_, mut bin) = v.entries();
        bin.sort_by(|a, b| b.moved.unwrap_or(b.modified).cmp(&a.moved.unwrap_or(a.modified)));
        let items: Vec<TrashItem> = bin.iter().map(|e| {
            let t = v.type_by_id(&e.type_id);
            let when = e.moved.unwrap_or(e.modified).and_utc().with_timezone(&chrono::Local).format("%d.%m.%Y %H:%M").to_string();
            TrashItem { title: ss(untitled(&e.title)), sub: ss(format!("{} · gelöscht am {when}", type_name(&t))), icon: ss(sym(&t.icon)) }
        }).collect();
        s.trash = bin;
        s.w().set_trash_items(model(items));
    });
}

fn trash_restore(i: usize) {
    let Some(e) = with_st(|s| s.trash.get(i).cloned()).flatten() else { return };
    let r = with_st(|s| s.vault.as_mut().map(|v| v.restore(&e.uuid))).flatten().unwrap_or(Ok(()));
    after_change(r, Some(trf("restored", &[("title", &untitled(&e.title))])));
    refresh_trash();
}

fn trash_delete(i: usize) {
    let Some(e) = with_st(|s| s.trash.get(i).cloned()).flatten() else { return };
    ask(tr("deletePermanently"), trf("deletePermanentlyConfirm", &[("title", &untitled(&e.title))]), tr("deletePermanently"), true, ConfirmAct::DeleteForever(e.uuid));
}

fn trash_empty() {
    let n = with_st(|s| s.trash.len()).unwrap_or(0);
    if n == 0 { return; }
    ask("Papierkorb leeren?".into(), format!("{n} Einträge werden endgültig gelöscht. Das lässt sich nicht rückgängig machen."), "Endgültig löschen".into(), true, ConfirmAct::EmptyTrash);
}

// ---- Ordner ------------------------------------------------------------------------------------

fn new_folder() {
    with_st(|s| {
        let parents = folder_choices(s, "Oberste Ebene", None);
        s.fe = Some(FolderEd { uuid: None, icon: String::new(), icon_png: None, parents: parents.iter().map(|p| p.0.clone()).collect() });
        let w = s.w();
        w.set_fe_new(true);
        w.set_fe_name(ss(""));
        w.set_fe_error(ss(""));
        w.set_fe_parents(smodel(parents.into_iter().map(|p| p.1).collect()));
        w.set_fe_parent_index(0);
    });
    fe_show_icon();
    with_st(|s| s.w().set_screen(ss("folder")));
}

fn folder_edit(p: usize) {
    let ok = with_st(|s| {
        let Some((Vis::Folder(k), _)) = s.visible.get(p).copied() else { return false };
        let f = s.folders[k].clone();
        let parents = folder_choices(s, "Oberste Ebene", Some(&f.uuid));
        let idx = parents.iter().position(|x| x.0 == f.parent).unwrap_or(0);
        s.fe = Some(FolderEd { uuid: Some(f.uuid.clone()), icon: f.icon.clone(), icon_png: f.icon_png.clone(), parents: parents.iter().map(|p| p.0.clone()).collect() });
        let w = s.w();
        w.set_fe_new(false);
        w.set_fe_name(ss(&f.name));
        w.set_fe_error(ss(""));
        w.set_fe_parents(smodel(parents.into_iter().map(|p| p.1).collect()));
        w.set_fe_parent_index(idx as i32);
        true
    }).unwrap_or(false);
    if !ok { return; }
    fe_show_icon();
    with_st(|s| s.w().set_screen(ss("folder")));
}

/// Symbolvorschau des Ordnereditors: Banklogo, eigenes Bild oder Symbol.
fn fe_show_icon() {
    with_st(|s| {
        let Some(fe) = s.fe.as_ref() else { return };
        let w = s.w();
        w.set_fe_symbols(smodel(FOLDER_SYMBOLS.iter().map(|n| icons::icon(n).to_string()).collect()));
        let sel = fe.icon.strip_prefix("sym:").and_then(|n| FOLDER_SYMBOLS.iter().position(|x| *x == n));
        w.set_fe_symbol_index(sel.map_or(-1, |i| i as i32));
        w.set_fe_icon(ss(folder_glyph(&fe.icon)));
        let scale = w.window().scale_factor();
        let (img, tint, text) = if let Some(b) = fe.icon.strip_prefix("bank:") {
            let name = s.tpl.bank(b).map(|x| x.name.clone()).unwrap_or_else(|| b.to_string());
            let img = bank_logo(&s.data_dir.join("logos"), b)
                .and_then(|src| card::logo_mark(&src, (54.0 * scale) as u32, (32.0 * scale) as u32)).map(Image::from_rgba8);
            let has = img.is_some();
            (img.unwrap_or_default(), true, if has { format!("Banklogo: {name}") } else { format!("Banklogo: {name} (Logo nicht auf dem Gerät)") })
        } else if fe.icon == "img" {
            let img = fe.icon_png.as_deref().and_then(|p| png_image(p, (36.0 * scale) as u32, (36.0 * scale) as u32)).map(Image::from_rgba8_premultiplied);
            (img.unwrap_or_default(), false, "Eigenes Bild (am PC gewählt)".to_string())
        } else if fe.icon.is_empty() {
            (Image::default(), false, "Ordner".to_string())
        } else {
            (Image::default(), false, "Symbol".to_string())
        };
        w.set_fe_icon_img(img);
        w.set_fe_icon_tint(tint);
        w.set_fe_icon_text(ss(text));
    });
}

fn fe_symbol(k: usize) {
    with_st(|s| { if let Some(fe) = s.fe.as_mut() { fe.icon = format!("sym:{}", FOLDER_SYMBOLS[k.min(FOLDER_SYMBOLS.len() - 1)]); fe.icon_png = None; } });
    fe_show_icon();
}

fn fe_bank() {
    let cur = with_st(|s| s.fe.as_ref().and_then(|f| f.icon.strip_prefix("bank:").map(String::from))).flatten();
    // Banken ohne Logodatei bleiben wählbar; ihr Ordner zeigt dann das Ordnersymbol.
    let all = bank_list("Kein Banklogo (Ordnersymbol)");
    open_pick("Banklogo wählen", PickTarget::FolderBank, all, cur.as_deref(), true);
}

fn fe_bank_chosen(id: &str) {
    with_st(|s| { if let Some(fe) = s.fe.as_mut() { fe.icon = if id.is_empty() { String::new() } else { format!("bank:{id}") }; fe.icon_png = None; } });
    fe_show_icon();
}

fn fe_save() {
    let Some((w, name, parent, fe)) = with_st(|s| {
        let w = s.w();
        let fe = s.fe.as_ref()?;
        let parent = fe.parents.get(w.get_fe_parent_index().max(0) as usize).cloned().unwrap_or_default();
        let name = w.get_fe_name().trim().to_string();
        Some((w, name, parent, (fe.uuid.clone(), fe.icon.clone(), fe.icon_png.clone())))
    }).flatten() else { return };
    if name.is_empty() { w.set_fe_error(ss("Bitte einen Namen eingeben.")); return; }
    let (uuid, icon, png) = fe;
    // Ein eigenes Bild (vom PC) bleibt nur, solange das Symbol „img“ ist; Banklogos speichert die PC-App nicht als Gruppenbild.
    let png = if icon == "img" { png } else { None };
    let r = with_st(|s| s.vault.as_mut().map(|v| match &uuid {
        Some(u) => v.update_folder(u, &name, &parent, &icon, png.clone()),
        None => v.create_folder(&name, &parent, &icon, png.clone()).map(|_| ()),
    })).flatten().unwrap_or(Ok(()));
    // Den Elternordner aufklappen, damit der neue bzw. verschobene Ordner zu sehen ist.
    if r.is_ok() { with_st(|s| { s.fe = None; if !parent.is_empty() { s.expanded.insert(parent.clone()); } s.w().set_screen(ss("list")); }); }
    after_change(r, Some(if uuid.is_some() { format!("Ordner „{name}“ gespeichert.") } else { format!("Ordner „{name}“ angelegt.") }));
}

fn fe_dissolve() {
    let Some((uuid, name)) = with_st(|s| { let u = s.fe.as_ref()?.uuid.clone()?; Some((u, s.w().get_fe_name().to_string())) }).flatten() else { return };
    ask("Ordner auflösen?".into(), format!("„{name}“ wird aufgelöst. Seine Einträge und Unterordner rutschen eine Ebene nach oben; nichts wird gelöscht."),
        "Auflösen".into(), true, ConfirmAct::Dissolve(uuid));
}

// ---- Neuer Eintrag: Typauswahl -----------------------------------------------------------------

fn new_entry() {
    with_st(|s| {
        let Some(v) = s.vault.as_ref() else { return };
        let items: Vec<TypeItem> = v.types().iter().map(|t| TypeItem { name: ss(type_name(t)), icon: ss(sym(&t.icon)) }).collect();
        let w = s.w();
        w.set_nt_types(model(items));
        w.set_screen(ss("newtype"));
    });
}

fn nt_pick(i: usize) {
    let Some(work) = with_st(|s| {
        let v = s.vault.as_mut()?;
        let t = v.types().get(i).cloned()?;
        Some(v.new_entry(&t.id))
    }).flatten() else { return };
    open_editor(work, true);
}

// ---- Editor ------------------------------------------------------------------------------------

fn open_editor(work: Entry, is_new: bool) {
    with_st(|s| {
        let custom = types::parse_extra_fields(work.values.get(EXTRA_FIELDS_KEY).map(String::as_str));
        let network_manual = !is_new && work.get("Network").is_some();
        let mut ed = Ed { is_new, title: work.title.clone(), work, custom, bank: None, bank_manual: false, network_manual, dirty: false,
                          back: false, more: false, revealed: HashSet::new(), rows: vec![], tpl: vec![], gen_target: None, folder_ids: vec![] };
        let pan = templates::digits(ed.work.get("Card Number").unwrap_or(""));
        if pan.len() >= 6 {
            let learned = s.vault.as_ref().map(|v| v.learned_bins()).unwrap_or_default();
            ed.bank = s.tpl.lookup_bin(&pan, &learned).map(|m| m.bank_id);
        }
        let folders = folder_choices(s, "Ohne Ordner (oberste Ebene)", None);
        ed.folder_ids = folders.iter().map(|f| f.0.clone()).collect();
        let fidx = ed.folder_ids.iter().position(|f| *f == ed.work.folder).unwrap_or(0);
        let w = s.w();
        w.set_ed_heading(ss(tr(if is_new { "newEntry" } else { "editEntry" })));
        w.set_ed_error(ss(""));
        w.set_ed_saving(false);
        w.set_ed_entry_title(ss(&ed.title));
        w.set_ed_folders(smodel(folders.into_iter().map(|f| f.1).collect()));
        w.set_ed_folder_index(fidx as i32);
        w.set_ed_preview(Image::default());
        w.set_gen_open(false);
        w.set_af_open(false);
        s.ed = Some(ed);
    });
    ed_rebuild(true);
    ed_templates();
    with_st(|s| s.w().set_screen(ss("editor")));
}

fn ed_type(s: &St) -> CardType {
    let ed = s.ed.as_ref().unwrap();
    s.vault.as_ref().map(|v| v.type_by_id(&ed.work.type_id)).unwrap_or_else(|| types::builtin_type("login").cloned().unwrap())
}

fn ed_design(s: &St) -> CardDesign {
    let ed = s.ed.as_ref().unwrap();
    ed.work.design.clone().unwrap_or_else(|| design_of(s, &ed.work, &ed_type(s)))
}

fn auto_title(s: &St) -> String {
    let ed = s.ed.as_ref().unwrap();
    let parts: Vec<&str> = [ed.work.get("Issuer"), ed.work.get("Product")].into_iter().flatten().filter(|x| !x.trim().is_empty()).collect();
    if !parts.is_empty() { return parts.join(" "); }
    let t = ed_type(s);
    let pan = templates::digits(ed.work.get("Card Number").unwrap_or(""));
    if pan.len() >= 4 { return format!("{} {}", type_name(&t), card::mask_pan(&pan)); }
    type_name(&t)
}

/// Feldliste des Editors; `full` baut das Modell neu, sonst werden nur geänderte Zeilen ersetzt
/// (der gerade getippte Text bleibt stehen) – wie ed_rebuild am PC.
fn ed_rebuild(full: bool) {
    with_st(|s| {
        if s.ed.is_none() || s.vault.is_none() { return; }
        let t = ed_type(s);
        let w = s.w();
        let mut rows: Vec<EdRow> = vec![];
        for g in FIELD_GROUPS {
            for f in t.fields.iter().filter(|f| f.group == g && !INTERNAL_KEYS.contains(&f.key.as_str())) { rows.push(EdRow::Field(f.clone(), false)); }
            if g == "card" && t.is_payment_card && t.fields.iter().any(|f| f.group == "card") { rows.push(EdRow::Bank); }
        }
        if t.show_as_card { rows.push(EdRow::Design); }
        let ed = s.ed.as_ref().unwrap();
        let type_keys: HashSet<&str> = t.fields.iter().map(|f| f.key.as_str()).collect();
        let mut known: HashSet<String> = type_keys.iter().map(|x| x.to_string()).collect();
        for f in &ed.custom { if !type_keys.contains(f.key.as_str()) { known.insert(f.key.clone()); rows.push(EdRow::Field(f.clone(), true)); } }
        let mut orphans: Vec<&String> = ed.work.values.keys().filter(|k| !INTERNAL_KEYS.contains(&k.as_str()) && !known.contains(*k)).collect();
        orphans.sort();
        for k in orphans { rows.push(EdRow::Field(FieldDef::custom(k, "text"), true)); }
        rows.push(EdRow::Add);

        let mut out = vec![];
        let mut last_group = String::new();
        let mut custom_header = false;
        for r in &rows {
            let mut header = String::new();
            let mut ef = EField { key: ss(""), label: ss(""), kind: ss(""), value: ss(""), options: smodel(vec![]), idx: 0, secret: false, revealed: false,
                                  header: ss(""), error: ss(""), hint: ss(""), custom: false, generator: false };
            match r {
                EdRow::Bank => ef.kind = ss("_bank"),
                EdRow::Design => { ef.kind = ss("_design"); header = tr("design"); }
                EdRow::Add => { ef.kind = ss("_add"); if !custom_header { header = tr("customFields"); } }
                EdRow::Field(f, custom) => {
                    if *custom { if !custom_header { header = tr("customFields"); custom_header = true; } }
                    else if f.group != last_group { header = tr(&format!("group_{}", f.group)); last_group = f.group.clone(); }
                    let v = ed.work.get(&f.key).unwrap_or("").to_string();
                    ef.key = ss(&f.key);
                    ef.label = ss(field_label(f));
                    ef.custom = *custom;
                    let kind = match f.kind.as_str() { "select" | "boolean" | "multiline" => f.kind.as_str(), "secret" | "password" => "text", k => k };
                    ef.kind = ss(kind);
                    ef.secret = f.protected || f.kind == "secret" || f.kind == "password";
                    ef.revealed = ed.revealed.contains(&f.key);
                    ef.generator = f.kind == "password";
                    match f.kind.as_str() {
                        "select" => {
                            let mut opts = f.options.clone();
                            if !v.is_empty() && !opts.contains(&v) { opts.push(v.clone()); }
                            ef.idx = opts.iter().position(|o| *o == v).map(|i| i as i32 + 1).unwrap_or(0);
                            let mut labels = vec![tr("none")];
                            labels.extend(opts.iter().map(|o| option_label(f, o)));
                            ef.options = smodel(labels);
                            ef.value = ss(&v);
                        }
                        "pan" => {
                            ef.value = ss(if v.is_empty() { String::new() } else { card::format_pan(&v) });
                            let d = templates::digits(&v);
                            let net = ed.work.get("Network").unwrap_or("");
                            if d.len() >= 12 {
                                if templates::luhn_valid(&d) {
                                    ef.hint = ss(if net.is_empty() { tr("luhnValid") } else { format!("{} · {}", tr("luhnValid"), trf("networkDetected", &[("network", &network_label(net))])) });
                                } else { ef.error = ss(tr("luhnInvalid")); }
                            } else if !net.is_empty() && !d.is_empty() {
                                ef.hint = ss(trf("networkDetected", &[("network", &network_label(net))]));
                            }
                        }
                        "expiry" => {
                            ef.value = ss(&v);
                            if !v.trim().is_empty() && v.trim().len() >= 4 && templates::normalize_expiry(&v).is_none() { ef.error = ss(tr("invalidExpiry")); }
                        }
                        _ => ef.value = ss(&v),
                    }
                }
            }
            ef.header = ss(header);
            out.push(ef);
        }
        if full {
            w.set_ed_fields(model(out));
        } else {
            let m = w.get_ed_fields();
            if m.row_count() != out.len() { w.set_ed_fields(model(out)); }
            else {
                for (i, r) in out.into_iter().enumerate() {
                    let old = m.row_data(i).unwrap();
                    // Den gerade getippten Text nicht überschreiben: nur Zusatzangaben vergleichen.
                    if old.error != r.error || old.hint != r.hint || old.idx != r.idx || old.revealed != r.revealed || old.label != r.label || old.kind != r.kind
                        || (old.kind == "select" && old.value != r.value) {
                        let mut n = r;
                        if n.kind != "select" && n.kind != "boolean" { n.value = old.value.clone(); }
                        m.set_row_data(i, n);
                    }
                }
            }
        }
        // Kopfzeilen
        let types = s.vault.as_ref().unwrap().types();
        w.set_ed_types(smodel(types.iter().map(type_name).collect()));
        w.set_ed_type_index(types.iter().position(|x| x.id == t.id).map_or(-1, |i| i as i32));
        w.set_ed_show_card(t.show_as_card);
        w.set_ed_title_hint(ss(auto_title(s)));
        let ed = s.ed.as_ref().unwrap();
        let bank_name = ed.bank.as_deref().and_then(|b| s.tpl.bank(b)).map(|b| b.name.clone());
        w.set_ed_bank_text(ss(match bank_name {
            None => format!("{}: {}", tr("bank"), tr("noBank")),
            Some(n) if ed.bank_manual => format!("{}: {n}", tr("bank")),
            Some(n) => trf("bankDetected", &[("bank", &n)]),
        }));
        let d = ed_design(s);
        w.set_ed_style_index(if d.text_style == TextStyleKind::Embossed { 0 } else { 1 });
        w.set_ed_style_note(ss(match s.cfg.style() {
            Some(st) => trf("textStyleGlobalActive", &[("style", &tr(if st == TextStyleKind::Embossed { "textStyleEmbossed" } else { "textStylePrinted" }))]),
            None => String::new(),
        }));
        w.set_ed_more(ed.more);
        s.ed.as_mut().unwrap().rows = rows;
    });
    ed_preview();
}

/// Kartenvorschau im Editor (unmaskiert, wie die Detailansicht), im Hintergrund gezeichnet.
fn ed_preview() {
    let Some(job) = with_st(|s| {
        if s.ed.is_none() || s.vault.is_none() { return None; }
        let t = ed_type(s);
        if !t.show_as_card { return None; }
        let ed = s.ed.as_ref().unwrap();
        let d = ed_design(s);
        let face = face_of(&ed.work, &t, false);
        let logos = logos_for(&s.data_dir.join("logos"), &d, face.network.as_deref());
        let bg = s.vault.as_ref().and_then(|v| background_of(v, &ed.work.uuid, &d));
        let w = s.w();
        let scale = w.window().scale_factor();
        let px = ((w.window().size().width as f32 - 32.0 * scale).min(400.0 * scale)).max(64.0) as f64;
        w.set_ed_portrait(d.orientation == design::Orientation::Portrait);
        s.ed_gen += 1;
        Some((s.ed_gen, d, face, logos, bg, ed.back, s.cfg.style(), px))
    }).flatten() else { return };
    let (g, d, face, logos, bg, back, style, px) = job;
    std::thread::spawn(move || {
        let svg = card::design_to_svg(&d, &face, back, style, &logos, bg.as_deref());
        // Hochformat: so hoch wie die Vorschaufläche (80 % der Breite), Querformat: volle Breite.
        let (pw, ph) = if d.orientation == design::Orientation::Portrait { let h = px * 0.8; (h / card::ASPECT, h) } else { card::card_size_px(px, d.orientation) };
        let Some(buf) = card::rasterize(&svg, pw.round() as u32, ph.round() as u32) else { return };
        let _ = slint::invoke_from_event_loop(move || {
            with_st(|s| { if s.ed_gen == g && s.ed.is_some() { s.w().set_ed_preview(Image::from_rgba8_premultiplied(buf)); } });
        });
    });
}

/// Vorlagen im Editor: Vorschläge zur Bank bzw. Grundmuster, mit „Weitere“ alle Banken (wie ed_templates am PC).
/// Fehlende Bilder werden im Hintergrund gezeichnet und nachgereicht.
fn ed_templates() {
    let Some((jobs, style, px)) = with_st(|s| {
        let ed = s.ed.as_ref()?;
        let t = ed_type(s);
        let face = { let mut f = face_of(&ed.work, &t, true); if f.number.is_none() { f.number = Some("4111111111111111".into()); f.masked = true; } f };
        let bank = ed.bank.as_deref().and_then(|b| s.tpl.bank(b));
        let mut list: Vec<(CardDesign, String, String, card::Face)> = vec![];
        let head = match bank { Some(b) => format!("Vorschläge für {}", b.name), None => "Vorschläge".into() };
        if let Some(b) = bank {
            for (i, p) in b.products.iter().enumerate() {
                let f = card::Face { issuer: Some(b.name.clone()), product: Some(p.product.clone()), network: p.network.clone().or(face.network.clone()), ..face.clone() };
                list.push((p.design.clone(), p.product.clone(), if i == 0 { head.clone() } else { String::new() }, f));
            }
        } else {
            for (i, d) in s.tpl.base.iter().enumerate() { list.push((d.clone(), d.name.clone(), if i == 0 { head.clone() } else { String::new() }, face.clone())); }
        }
        if ed.more {
            if bank.is_some() {
                for (i, d) in s.tpl.base.iter().enumerate() { list.push((d.clone(), d.name.clone(), if i == 0 { "Grundmuster".into() } else { String::new() }, face.clone())); }
            }
            let mut banks: Vec<&templates::BankProfile> = s.tpl.banks.iter().filter(|b| Some(b.id.as_str()) != ed.bank.as_deref() && !b.products.is_empty()).collect();
            banks.sort_by(|a, b| a.country.cmp(&b.country).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
            for b in banks {
                for (i, p) in b.products.iter().enumerate() {
                    let f = card::Face { issuer: Some(b.name.clone()), product: Some(p.product.clone()), network: p.network.clone().or(face.network.clone()), ..face.clone() };
                    let land = match b.country.as_str() { "DE" => "Deutschland", "PE" => "Peru", "AT" => "Österreich", x => x };
                    list.push((p.design.clone(), p.product.clone(), if i == 0 { format!("{land} · {}", b.name) } else { String::new() }, f));
                }
            }
        }
        let scale = s.w().window().scale_factor();
        let px = (122.0 * scale).round() as f64;
        let style = s.cfg.style();
        let cur = ed_design(s).id;
        let logo_dir = s.data_dir.join("logos");
        let mut items = vec![];
        let mut jobs = vec![];
        for (k, (d, name, header, f)) in list.into_iter().enumerate() {
            let key = format!("tpl|{}|{}|{}|{:?}|{:?}", d.id, px, f.number.as_deref().unwrap_or(""), f.network, style);
            let img = match s.img_cache.get(&key) {
                Some(i) => i.clone(),
                None => { let logos = logos_for(&logo_dir, &d, f.network.as_deref()); jobs.push((k, key, d.clone(), f, logos)); Image::default() }
            };
            items.push(Tpl { id: ss(&d.id), name: ss(name), img, selected: d.id == cur, header: ss(header) });
        }
        let ids: Vec<String> = items.iter().map(|t| t.id.to_string()).collect();
        s.ed.as_mut().unwrap().tpl = ids;
        s.tpl_model.set_vec(items);
        Some((jobs, style, px))
    }).flatten() else { return };
    if jobs.is_empty() { return; }
    std::thread::spawn(move || {
        for (k, key, d, f, logos) in jobs {
            let svg = card::design_to_svg(&d, &f, false, style, &logos, None);
            let (pw, ph) = card::card_size_px(px, d.orientation);
            let Some(buf) = card::rasterize(&svg, pw.round() as u32, ph.round() as u32) else { continue };
            let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let stop2 = stop.clone();
            let _ = slint::invoke_from_event_loop(move || {
                with_st(|s| {
                    let img = Image::from_rgba8_premultiplied(buf);
                    if s.img_cache.len() > 800 { s.img_cache.clear(); }
                    s.img_cache.insert(key, img.clone());
                    // Editor geschlossen oder Vorlagen neu aufgebaut: nur zwischenspeichern.
                    if s.ed.is_none() { stop2.store(true, std::sync::atomic::Ordering::Relaxed); return; }
                    if s.ed.as_ref().is_some_and(|e| e.tpl.get(k).is_some_and(|id| *id == d.id)) {
                        if let Some(mut t) = s.tpl_model.row_data(k) { t.img = img; s.tpl_model.set_row_data(k, t); }
                    }
                });
            });
            if stop.load(std::sync::atomic::Ordering::Relaxed) { break; }
        }
    });
}

/// Markierung der gewählten Vorlage nachziehen.
fn ed_tpl_mark() {
    with_st(|s| {
        if s.ed.is_none() { return; }
        let cur = ed_design(s).id;
        for k in 0..s.tpl_model.row_count() {
            if let Some(mut t) = s.tpl_model.row_data(k) {
                let sel = t.id == cur.as_str();
                if t.selected != sel { t.selected = sel; s.tpl_model.set_row_data(k, t); }
            }
        }
    });
}

fn ed_field_def(s: &St, i: usize) -> Option<FieldDef> {
    match s.ed.as_ref()?.rows.get(i)? { EdRow::Field(f, _) => Some(f.clone()), _ => None }
}

fn ed_field_edited(i: usize, text: String) {
    let templates_changed = with_st(|s| {
        let f = ed_field_def(s, i)?;
        let t = ed_type(s);
        let learned = s.vault.as_ref().map(|v| v.learned_bins()).unwrap_or_default();
        let tpl = s.tpl.clone();
        let ed = s.ed.as_mut().unwrap();
        ed.dirty = true;
        let mut changed = false;
        if f.kind == "pan" {
            let d = templates::digits(&text);
            ed.work.set(&f.key, &d);
            if f.key == "Card Number" {
                let m = if d.len() >= 6 { tpl.lookup_bin(&d, &learned) } else { None };
                if t.is_payment_card && !ed.network_manual {
                    let net = m.as_ref().and_then(|m| m.network.clone()).or_else(|| templates::detect_network(&d).map(String::from));
                    ed.work.set("Network", net.as_deref().unwrap_or(""));
                    if let Some(k) = m.as_ref().and_then(|m| m.kind.clone()) { if ed.work.get("Card Kind").is_none() { ed.work.set("Card Kind", &k); } }
                }
                if !ed.bank_manual {
                    let nb = m.map(|m| m.bank_id);
                    if nb != ed.bank { ed.bank = nb; changed = true; }
                }
            }
        } else {
            let v = match f.kind.as_str() { "expiry" | "date" => text.trim().to_string(), _ => text };
            ed.work.set(&f.key, &v);
        }
        Some(changed)
    }).flatten();
    let Some(changed) = templates_changed else { return };
    ed_rebuild(false);
    if changed { ed_templates(); }
}

fn ed_field_index(i: usize, idx: i32) {
    let ok = with_st(|s| {
        let Some(f) = ed_field_def(s, i) else { return false };
        let ed = s.ed.as_mut().unwrap();
        let mut opts = f.options.clone();
        let cur = ed.work.get(&f.key).unwrap_or("").to_string();
        if !cur.is_empty() && !opts.contains(&cur) { opts.push(cur); }
        let v = if idx <= 0 { String::new() } else { opts.get(idx as usize - 1).cloned().unwrap_or_default() };
        if f.key == "Network" { ed.network_manual = true; }
        ed.work.set(&f.key, &v);
        ed.dirty = true;
        true
    }).unwrap_or(false);
    if ok { ed_rebuild(false); }
}

fn ed_reveal(i: usize) {
    let ok = with_st(|s| {
        let Some(f) = ed_field_def(s, i) else { return false };
        let ed = s.ed.as_mut().unwrap();
        if !ed.revealed.remove(&f.key) { ed.revealed.insert(f.key); }
        true
    }).unwrap_or(false);
    // Neu aufbauen, damit das Eingabefeld zwischen Passwort- und Textfeld wechselt.
    if ok { ed_rebuild(true); }
}

fn ed_type_changed(idx: usize) {
    let ok = with_st(|s| {
        let Some(t) = s.vault.as_ref().and_then(|v| v.types().get(idx).cloned()) else { return false };
        let Some(ed) = s.ed.as_mut() else { return false };
        if t.id == ed.work.type_id { return false; }
        ed.work.type_id = t.id.clone();
        for f in &t.fields {
            if let Some(dv) = f.default_value.as_deref().filter(|d| !d.is_empty()) { if ed.work.get(&f.key).is_none() { ed.work.set(&f.key, dv); } }
        }
        ed.dirty = true;
        true
    }).unwrap_or(false);
    if ok { ed_rebuild(true); ed_templates(); }
}

fn ed_folder_changed(idx: usize) {
    with_st(|s| {
        let Some(ed) = s.ed.as_mut() else { return };
        if let Some(f) = ed.folder_ids.get(idx).cloned() { if f != ed.work.folder { ed.work.folder = f; ed.dirty = true; } }
    });
}

fn ed_choose_bank() {
    let cur = with_st(|s| s.ed.as_ref().and_then(|e| e.bank.clone())).flatten();
    let all = bank_list(&tr("noBank"));
    open_pick(&tr("chooseBank"), PickTarget::EdBank, all, Some(cur.as_deref().unwrap_or("")), true);
}

fn ed_bank_chosen(id: Option<String>) {
    with_st(|s| {
        let name = id.as_deref().and_then(|b| s.tpl.bank(b)).map(|b| b.name.clone());
        let Some(ed) = s.ed.as_mut() else { return };
        ed.bank_manual = true;
        ed.bank = id;
        ed.dirty = true;
        if let Some(n) = name { if ed.work.get("Issuer").is_none() { ed.work.set("Issuer", &n); } }
    });
    ed_rebuild(true);
    ed_templates();
}

fn ed_set_design(d: CardDesign) {
    with_st(|s| { if let Some(ed) = s.ed.as_mut() { ed.work.design = Some(d); ed.dirty = true; } });
    ed_rebuild(false);
    ed_tpl_mark();
}

fn ed_style(i: i32) {
    let Some(mut d) = with_st(|s| s.ed.as_ref().map(|_| ed_design(s))).flatten() else { return };
    d.text_style = if i == 0 { TextStyleKind::Embossed } else { TextStyleKind::Printed };
    ed_set_design(d);
}

fn ed_template(id: &str) {
    let Some(d) = with_st(|s| s.tpl.design_by_id(id).cloned()).flatten() else { return };
    // Eigenes Hintergrundbild und Ausrichtung des bisherigen Designs gehen mit der Vorlage verloren – wie am PC.
    ed_set_design(d);
}

fn ed_flip() {
    with_st(|s| { if let Some(ed) = s.ed.as_mut() { ed.back = !ed.back; } });
    ed_preview();
}

fn ed_toggle_more() {
    with_st(|s| { if let Some(ed) = s.ed.as_mut() { ed.more = !ed.more; let m = ed.more; s.w().set_ed_more(m); } });
    ed_templates();
}

fn ed_add_field() {
    with_st(|s| {
        let w = s.w();
        w.set_af_name(ss(""));
        w.set_af_error(ss(""));
        w.set_af_kinds(smodel(CUSTOM_KINDS.iter().map(|k| t_or(&format!("fieldKind_{k}"), k)).collect()));
        w.set_af_kind(0);
        w.set_af_protected(false);
        w.set_af_open(true);
    });
}

fn af_ok() {
    let ok = with_st(|s| {
        let w = s.w();
        let Some(ed) = s.ed.as_ref() else { w.set_af_open(false); return false };
        let name = w.get_af_name().trim().to_string();
        let t = ed_type(s);
        let mut existing: HashSet<String> = t.fields.iter().map(|f| f.key.to_lowercase()).collect();
        existing.extend(ed.custom.iter().map(|f| f.key.to_lowercase()));
        existing.extend(ed.work.values.keys().map(|k| k.to_lowercase()));
        let err = if name.is_empty() { Some("fieldRequired") }
            else if existing.contains(&name.to_lowercase()) || INTERNAL_KEYS.iter().any(|k| k.eq_ignore_ascii_case(&name)) { Some("fieldNameTaken") } else { None };
        if let Some(k) = err { w.set_af_error(ss(tr(k))); return false; }
        let kind = CUSTOM_KINDS[w.get_af_kind().clamp(0, CUSTOM_KINDS.len() as i32 - 1) as usize];
        let mut f = FieldDef::custom(&name, kind);
        f.custom_label = Some(name.clone());
        f.protected = w.get_af_protected() || kind == "secret" || kind == "password";
        f.group = "other".into();
        w.set_af_open(false);
        let ed = s.ed.as_mut().unwrap();
        ed.custom.push(f);
        ed.dirty = true;
        true
    }).unwrap_or(false);
    if ok { ed_rebuild(true); }
}

fn ed_remove_field(i: usize) {
    let ok = with_st(|s| {
        let Some(f) = ed_field_def(s, i) else { return false };
        let ed = s.ed.as_mut().unwrap();
        ed.custom.retain(|d| d.key != f.key);
        ed.work.set(&f.key, "");
        ed.dirty = true;
        true
    }).unwrap_or(false);
    if ok { ed_rebuild(true); }
}

// ---- Passwortgenerator -------------------------------------------------------------------------

fn ed_generate(i: usize) {
    with_st(|s| { if let Some(ed) = s.ed.as_mut() { ed.gen_target = Some(i); } s.w().set_gen_open(true); });
    gen_refresh();
}

fn gen_refresh() {
    with_st(|s| {
        let w = s.w();
        let pw = pwgen::generate(w.get_gen_length().round().max(8.0) as usize, w.get_gen_lower(), w.get_gen_upper(), w.get_gen_digits(), w.get_gen_symbols(), w.get_gen_ambiguous()).unwrap_or_default();
        let lvl = pwgen::strength(&pw);
        let key = ["strength_veryWeak", "strength_weak", "strength_fair", "strength_strong", "strength_veryStrong"][lvl.min(4)];
        w.set_gen_strength(ss(format!("{} ({} bit)", trf("strength", &[("level", &tr(key))]), pwgen::entropy_bits(&pw).round())));
        w.set_gen_level(lvl as i32);
        w.set_gen_value(ss(pw));
    });
}

fn gen_apply() {
    let ok = with_st(|s| {
        let w = s.w();
        w.set_gen_open(false);
        let pw = w.get_gen_value().to_string();
        if pw.is_empty() { return false; }
        let Some(i) = s.ed.as_mut().and_then(|e| e.gen_target.take()) else { return false };
        let Some(f) = ed_field_def(s, i) else { return false };
        let ed = s.ed.as_mut().unwrap();
        ed.work.set(&f.key, &pw);
        ed.dirty = true;
        true
    }).unwrap_or(false);
    // Neues Modell, damit das Eingabefeld den erzeugten Wert zeigt.
    if ok { ed_rebuild(true); }
}

// ---- Speichern / Abbrechen ---------------------------------------------------------------------

fn ed_save() {
    enum Out { Err(String), Saved { uuid: String, learned: Option<String> } }
    let out = with_st(|s| {
        if s.ed.is_none() || s.vault.is_none() { return None; }
        let t = ed_type(s);
        let auto = auto_title(s);
        let w = s.w();
        let ed = s.ed.as_mut().unwrap();
        for f in t.fields.iter().chain(ed.custom.iter()) {
            if f.kind == "expiry" {
                if let Some(v) = ed.work.get(&f.key).map(String::from) {
                    match templates::normalize_expiry(&v) { Some(n) => ed.work.set(&f.key, &n), None => return Some(Out::Err(format!("{}: {}", field_label(f), t_or("invalidExpiry", "MM/JJ")))) }
                }
            }
        }
        let extra = if ed.custom.is_empty() { String::new() } else { serde_json::Value::Array(ed.custom.iter().map(FieldDef::to_json).collect()).to_string() };
        ed.work.set(EXTRA_FIELDS_KEY, &extra);
        let title = w.get_ed_entry_title().trim().to_string();
        ed.work.title = if title.is_empty() { auto } else { title };
        ed.work.modified = chrono::Utc::now().naive_utc();
        let mut work = ed.work.clone();
        let (bank, manual, is_new) = (ed.bank.clone(), ed.bank_manual, ed.is_new);
        let v = s.vault.as_mut().unwrap();
        if is_new {
            // Frische Kennung holen: falls der Tresor inzwischen neu geladen wurde (Abgleich, Autofill),
            // kennt er den beim Öffnen vorgemerkten neuen Eintrag nicht mehr.
            let fresh = v.new_entry(&work.type_id);
            work.uuid = fresh.uuid;
            work.created = fresh.created;
        }
        if let Err(e) = v.upsert(&work) { return Some(Out::Err(trf("saveFailed", &[("error", &e.to_string())]))); }
        let pan = templates::digits(work.get("Card Number").unwrap_or(""));
        let mut learned = None;
        if let (true, Some(b)) = (manual, bank) {
            if pan.len() >= 6 {
                let prefix = pan[..6].to_string();
                if v.learned_bins().get(&prefix) != Some(&b) && v.learn_bin(&prefix, &b).is_ok() {
                    learned = Some(trf("bankLearned", &[("prefix", &prefix), ("bank", &s.tpl.bank(&b).map(|x| x.name.clone()).unwrap_or(b.clone()))]));
                }
            }
        }
        Some(Out::Saved { uuid: work.uuid, learned })
    }).flatten();
    match out {
        None => {}
        Some(Out::Err(m)) => { with_st(|s| s.w().set_ed_error(ss(m))); }
        Some(Out::Saved { uuid, learned }) => {
            close_editor_quiet();
            after_change(Ok(()), Some(learned.unwrap_or_else(|| "Gespeichert.".into())));
            open_uuid(&uuid);
        }
    }
}

pub fn ed_cancel() {
    let dirty = with_st(|s| s.ed.as_ref().map(|e| e.dirty || s.w().get_ed_entry_title() != e.title.as_str())).flatten();
    match dirty {
        Some(true) => ask(tr("discardChangesTitle"), tr("discardChangesText"), tr("discard"), true, ConfirmAct::Discard),
        Some(false) => close_editor(),
        None => { with_st(|s| s.w().set_screen(ss("list"))); }
    }
}

/// Editor schließen; zurück zur Detailansicht (beim Bearbeiten) bzw. zur Liste (neuer Eintrag).
fn close_editor() {
    let back_to = with_st(|s| s.ed.as_ref().filter(|e| !e.is_new).map(|e| e.work.uuid.clone())).flatten();
    close_editor_quiet();
    match back_to {
        Some(u) if detail_uuid().as_deref() == Some(u.as_str()) => { with_st(|s| s.w().set_screen(ss("detail"))); }
        _ => { with_st(|s| s.w().set_screen(ss("list"))); }
    }
}

fn close_editor_quiet() {
    with_st(|s| {
        s.ed = None;
        s.ed_gen += 1;
        s.tpl_model.set_vec(vec![]);
        let w = s.w();
        w.set_ed_fields(model(vec![]));
        w.set_ed_preview(Image::default());
        w.set_ed_entry_title(ss(""));
        w.set_gen_open(false);
        w.set_af_open(false);
    });
}

// ---- Einstellungen: Tresorname, Hauptpasswort --------------------------------------------------

fn st_rename(name: &str) {
    let name = name.trim().to_string();
    if name.is_empty() { flash("Bitte einen Namen eingeben."); return; }
    let r = with_st(|s| s.vault.as_mut().map(|v| v.rename(&name))).flatten().unwrap_or(Ok(()));
    let ok = r.is_ok();
    after_change(r, Some(format!("Der Tresor heißt jetzt „{name}“.")));
    if ok { with_st(|s| { s.show_cfg(); s.w().set_screen(ss("settings")); }); }
}

fn open_pwchange() {
    with_st(|s| { let w = s.w(); w.set_pc_error(ss("")); w.set_pc_busy(false); w.set_screen(ss("pwchange")); });
}

fn pc_submit(a: &str, b: &str, c: &str) {
    let Some(w) = with_st(|s| s.w()) else { return };
    let ok_old = with_st(|s| s.vault.as_ref().is_some_and(|v| v.verify_password(a))).unwrap_or(false);
    if !ok_old { w.set_pc_error(ss(tr("wrongPassword"))); return; }
    if b.chars().count() < MIN_PW { w.set_pc_error(ss(trf("passwordTooShort", &[("min", &MIN_PW.to_string())]))); return; }
    if b != c { w.set_pc_error(ss(tr("passwordsDoNotMatch"))); return; }
    let had_bio = bio_ok();
    let r = with_st(|s| s.vault.as_mut().map(|v| v.change_password(b))).flatten().unwrap_or(Ok(()));
    match r {
        Err(e) => w.set_pc_error(ss(trf("saveFailed", &[("error", &e.to_string())]))),
        Ok(()) => {
            with_st(|s| s.password = b.to_string());
            w.set_screen(ss("settings"));
            sync_android::push(true);
            if had_bio {
                // Der Fingerabdruck hat noch das alte Passwort verschlüsselt: verwerfen und mit dem neuen einrichten.
                call_void("bioClear");
                if let Some(dir) = with_st(|s| s.data_dir.clone()) {
                    if let Some(f) = vault_path(&dir).and_then(|p| p.file_name().map(|f| f.to_string_lossy().into_owned())) { let _ = std::fs::write(dir.join("bio_tresor"), f); }
                }
                w.set_bio_enrolled(false);
                call_void_str("bioEnroll", b);
                flash("Hauptpasswort geändert. Bitte den Fingerabdruck neu bestätigen.");
            } else {
                flash(tr("passwordChanged"));
            }
        }
    }
}

// ---- Verbinden ---------------------------------------------------------------------------------

pub fn connect(w: &AppWindow) {
    w.on_new_entry(new_entry);
    w.on_new_folder(new_folder);
    w.on_folder_edit(|p| folder_edit(p as usize));
    w.on_open_trash(open_trash);
    w.on_d_favorite_toggle(d_favorite);
    w.on_d_edit(d_edit);
    w.on_d_move(d_move);
    w.on_d_trash(d_trash);
    w.on_nt_pick(|i| nt_pick(i as usize));
    w.on_ed_type_changed(|i| ed_type_changed(i as usize));
    w.on_ed_folder_changed(|i| ed_folder_changed(i.max(0) as usize));
    w.on_ed_field_edited(|i, t| ed_field_edited(i as usize, t.to_string()));
    w.on_ed_field_index(|i, k| ed_field_index(i as usize, k));
    w.on_ed_field_reveal(|i| ed_reveal(i as usize));
    w.on_ed_field_generate(|i| ed_generate(i as usize));
    w.on_ed_field_remove(|i| ed_remove_field(i as usize));
    w.on_ed_add_field(ed_add_field);
    w.on_ed_choose_bank(ed_choose_bank);
    w.on_ed_style(ed_style);
    w.on_ed_template(|id| ed_template(&id));
    w.on_ed_toggle_more(ed_toggle_more);
    w.on_ed_flip(ed_flip);
    w.on_ed_save(ed_save);
    w.on_ed_cancel(ed_cancel);
    w.on_gen_refresh(gen_refresh);
    w.on_gen_apply(gen_apply);
    w.on_af_ok(af_ok);
    w.on_pick_filter_changed(|q| pick_filter(&q));
    w.on_pick_chosen(|i| pick_chosen(i.max(0) as usize));
    w.on_confirm_result(confirm_result);
    w.on_trash_restore(|i| trash_restore(i as usize));
    w.on_trash_delete(|i| trash_delete(i as usize));
    w.on_trash_empty(trash_empty);
    w.on_fe_symbol(|k| fe_symbol(k.max(0) as usize));
    w.on_fe_bank(fe_bank);
    w.on_fe_save(fe_save);
    w.on_fe_dissolve(fe_dissolve);
    w.on_st_rename(|n| st_rename(&n));
    w.on_open_pwchange(open_pwchange);
    w.on_pc_submit(|a, b, c| pc_submit(&a, &b, &c));
}
