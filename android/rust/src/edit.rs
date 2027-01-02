//! Bearbeiten auf dem Handy: Editor (wie open_editor/ed_* in der PC-App), Typauswahl, Favorit, Papierkorb,
//! Ordner, Verschieben, Rückfragen, Auswahllisten, Passwortgenerator, Hauptpasswort und Tresorname.
//! Jede Änderung wird sofort in die KDBX gespeichert; danach verteilt der Abgleich den neuen Stand.

use crate::*;
use crate::design::{CardDesign, TextStyleKind};
use crate::types::{CardType, FieldDef, EXTRA_FIELDS_KEY, INTERNAL_KEYS};
use crate::vault::{Entry, VaultError};
use slint::ModelRc;

/// Feldarten für eigene Felder (wie CUSTOM_KINDS am PC); die Auswahllisten stehen am Ende (ab `CUSTOM_SELECT_FROM`
/// mit Eingabe der Einträge, 7.10).
const CUSTOM_KINDS: [&str; 18] = ["text", "multiline", "number", "secret", "password", "phone", "email", "url", "link", "iban", "bic", "expiry", "date", "boolean", "pan", "username",
    "select", "select_free"];
const CUSTOM_SELECT_FROM: usize = 16;
/// Ordnersymbole (Material-Namen aus src/icons.rs); gespeichert als „sym:<Name>“.
const FOLDER_SYMBOLS: [&str; 35] = ["folder_outlined", "folder_special_outlined", "credit_card", "account_balance", "savings_outlined", "payments_outlined",
    "euro_outlined", "attach_money_outlined", "shopping_bag_outlined", "local_grocery_store_outlined", "storefront_outlined", "receipt_outlined",
    "home_outlined", "apartment_outlined", "work_outline", "school_outlined", "health_and_safety_outlined", "medical_services_outlined",
    "local_hospital_outlined", "family_restroom_outlined", "pets_outlined", "flight", "train_outlined", "directions_car_outlined",
    "directions_bus_outlined", "beach_access_outlined", "restaurant_outlined", "sports_esports_outlined", "card_giftcard_outlined",
    "loyalty_outlined", "public_outlined", "wifi", "key", "shield_outlined", "star"];
const MIN_PW: usize = 8;

/// Kennungsfelder der Bezahldienste; welche ein Anbieter nutzt, sagt `provider_fields` (wie am PC).
const PROVIDER_ID_FIELDS: [&str; 5] = ["Phone", "Email", "Pix Key", "UserName", "Linked Account"];

/// Felder, die ein Bezahldienst wirklich nutzt (leer gewählt oder unbekannt: alle).
pub fn provider_fields(id: &str) -> Vec<&'static str> {
    match id {
        "yape" | "plin" | "bim" | "tunki" | "bizum" | "mbway" | "swish" | "twint" | "vipps" | "nequi" | "daviplata" | "alipay" | "wechatpay" => vec!["Phone"],
        "pix" => vec!["Pix Key"],
        "paypal" => vec!["Email", "UserName"],
        "wise" | "revolut" => vec!["Email", "Phone", "UserName"],
        "wero" | "zelle" => vec!["Phone", "Email"],
        "mercadopago" => vec!["Email", "Phone", "Linked Account"],
        "codi" => vec!["Phone", "Linked Account"],
        "venmo" | "cashapp" => vec!["UserName", "Phone"],
        "upi" => vec!["UserName", "Phone"],
        _ => PROVIDER_ID_FIELDS.to_vec(),
    }
}

/// Regionen der Bezahldienste für die Anbieterauswahl.
const PROVIDER_REGIONS: [(&str, &[&str]); 5] = [
    ("regionPeru", &["yape", "plin", "bim", "tunki"]),
    ("regionLatam", &["pix", "mercadopago", "nequi", "daviplata", "codi"]),
    ("regionEurope", &["paypal", "wero", "revolut", "wise", "bizum", "mbway", "twint", "swish", "vipps"]),
    ("regionNorthAmerica", &["zelle", "venmo", "cashapp"]),
    ("regionAsia", &["upi", "alipay", "wechatpay"]),
];

fn tr(k: &str) -> String { i18n::tr(k, crate::sprache::aktuell()) }
fn trf(k: &str, a: &[(&str, &str)]) -> String { i18n::trf(k, crate::sprache::aktuell(), a) }
fn t_or(k: &str, fallback: &str) -> String { if i18n::has(k) { tr(k) } else { fallback.to_string() } }
fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> { ModelRc::new(VecModel::from(v)) }
fn smodel(v: Vec<String>) -> ModelRc<SharedString> { model(v.into_iter().map(SharedString::from).collect()) }

pub fn type_name(t: &CardType) -> String {
    if let Some(k) = t.name_key.as_deref().filter(|k| i18n::has(k)) { return tr(k); }
    if let Some(c) = t.custom_name.as_deref().filter(|c| !c.trim().is_empty()) { return c.to_string(); }
    t.id.clone()
}

pub fn network_label(id: &str) -> String { t_or(&format!("network_{id}"), id) }

fn untitled(t: &str) -> String { if t.is_empty() { tr("untitled") } else { t.to_string() } }

// ---- Zustand -----------------------------------------------------------------------------------

pub enum EdRow { Field(FieldDef, bool), Title, Design, Flaeche, Add }

pub struct Ed {
    pub(crate) is_new: bool,
    /// Stand, mit dem die Bearbeitung begann (für `Vault::speichern_ab`)
    pub(crate) basis: Entry,
    pub(crate) work: Entry,
    pub(crate) title: String,
    pub(crate) custom: Vec<FieldDef>,
    /// Bank (Kennung der Bankliste) und ob der Benutzer sie gewählt hat
    pub(crate) bank: Option<String>,
    pub(crate) bank_manual: bool,
    pub(crate) bm: bank::BankStand,
    /// Aus MRZ bzw. QR-Code übernommene Felder (Marken „aus MRZ“, „aus QR“)
    pub(crate) from_mrz: HashSet<String>,
    pub(crate) from_qr: HashSet<String>,
    /// Aus dem Pass-Chip übernommene Felder (Marke „Chip“)
    pub(crate) from_chip: HashSet<String>,
    /// Offener Übernehmen-Bildschirm (Kamera, Foto oder Chip)
    pub(crate) uebernahme: Option<crate::einlesen::Uebernahme>,
    /// Anhänge, die erst beim Speichern in den Tresor kommen (Lichtbild aus dem Chip)
    pub(crate) pending: Vec<(String, Vec<u8>)>,
    /// Gespeicherte Anhänge, die beim Speichern des Eintrags entfernt werden
    pub(crate) removed: Vec<String>,
    pub(crate) dirty: bool,
    pub(crate) back: bool,
    pub(crate) more: bool,
    pub(crate) revealed: HashSet<String>,
    pub(crate) rows: Vec<EdRow>,
    /// Kennungen der Vorlagen im Streifen (für die Markierung der gewählten)
    pub(crate) tpl: Vec<String>,
    pub(crate) gen_target: Option<usize>,
    pub(crate) folder_ids: Vec<String>,
    /// Kartentypen in der Auswahl (ohne die alte „Debitkarte“, außer sie ist gewählt)
    pub(crate) type_map: Vec<String>,
    /// Feld, für das ein Bild gewählt wird (QR-Code, „MRZ“, „page“ = Foto der Datenseite, „visa:<Kennung>“ = Visumseite)
    pub(crate) bild_fuer: Option<String>,
    /// Reisepass: Kennungen der Visa in der Tabelle des Editors
    pub(crate) visa_ids: Vec<String>,
    /// „Zwei-Faktor-Code einrichten“ gedrückt: Zeile für das Feld `otp` bleibt auch leer stehen.
    pub(crate) totp_row: bool,
}

pub enum ConfirmAct { Discard, DeleteForever(String), EmptyTrash, Dissolve(String), Autofill, Widget, Schritt, Daten, EigeneBankdaten, Logos,
    /// vorgemerkte Anmeldung speichern bzw. verwerfen
    Eingang(crate::eingang::Neu, crate::eingang::Stand), EingangWeg(crate::eingang::Neu),
    /// Kartentyp löschen bzw. auf die Vorgabe zurücksetzen; Schlüsseldatei abschaffen
    TypLoeschen(String), SchluesselWeg,
    /// Nur ein Hinweis mit „Schließen“ (leere Beschriftung bei `ask`)
    Hinweis,
    /// Entwurf von vor dem Sperren weiter bearbeiten bzw. verwerfen
    Entwurf(std::path::PathBuf), EntwurfWeg(std::path::PathBuf),
    /// Gekoppeltes Gerät entfernen; Sicherungen eines entfernten Tresors löschen
    GeraetWeg(String), SicherungenWeg(std::path::PathBuf) }

pub enum PickTarget { EdBank, EdValue(String, bool), Provider, FolderBank, Move(String), Schluessel }

/// Offene Auswahlliste: alle Zeilen mit dem Wert, den sie eintragen (`None` = Überschrift), und die gezeigten.
pub struct PickAct { target: PickTarget, all: Vec<(PickRow, Option<String>)>, shown: Vec<usize> }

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
pub(crate) fn after_change(r: Result<(), VaultError>, ok_msg: Option<String>) -> bool {
    let ok = r.is_ok();
    match r {
        Err(e) => flash(trf("saveFailed", &[("error", &e.to_string())])),
        Ok(()) => { if let Some(m) = ok_msg { flash(m); } }
    }
    gespeichert_melden();
    reload_list();
    if ok { sync_android::push(true); }
    ok
}

/// Nach dem Speichern: fremde Änderungen übernommen, oder die Sicherung davor gelang nicht?
pub(crate) fn gespeichert_melden() {
    let Some((fremd, sicherung)) = with_st(|s| s.vault.as_mut().map(|v| (std::mem::take(&mut v.zusammengefuehrt), v.backup_issue.take()))).flatten() else { return };
    if fremd { flash(tr("vaultMergedOutside")); }
    if let Some(e) = sicherung { flash(trf("errBackupFailed", &[("error", &e)])); }
}

/// Lebenden Eintrag aus dem geöffneten Tresor holen.
fn entry(uuid: &str) -> Option<Entry> {
    with_st(|s| s.vault.as_mut().and_then(|v| v.entries().0.into_iter().find(|e| e.uuid == uuid))).flatten()
}

fn detail_uuid() -> Option<String> { with_st(|s| s.detail.as_ref().map(|d| d.uuid.clone())).flatten() }

// ---- Rückfragen und Auswahllisten ---------------------------------------------------------------

pub(crate) fn ask(title: String, text: String, label: String, danger: bool, act: ConfirmAct) {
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

/// Frage „Anmeldungen automatisch ausfüllen?“ mit Sprung in die Android-Auswahl des Autofill-Dienstes.
pub fn ask_autofill() {
    let tr = crate::tr;   // mit den eigenen Texten für iPhone und iPad
    ask(tr("andAutofillAskTitle"), tr("andAutofillAskText"), tr("andAutofillSetup"), false, ConfirmAct::Autofill);
}

pub fn confirm_result(ok: bool) {
    let Some(act) = with_st(|s| { s.w().set_confirm_open(false); s.confirm.take() }).flatten() else { return };
    if !ok {
        match act {
            ConfirmAct::Daten => crate::daten::abgelehnt(),
            ConfirmAct::Eingang(n, _) => crate::eingang::abgelehnt(n),
            ConfirmAct::EingangWeg(n) => crate::eingang::behalten(n),
            ConfirmAct::Entwurf(p) => crate::entwurf_handy::abgelehnt(p),
            ConfirmAct::EntwurfWeg(p) => crate::entwurf_handy::behalten(p),
            ConfirmAct::Autofill => crate::eingang::nach_entsperren(),
            ConfirmAct::Hinweis => crate::nach_entsperren(),
            _ => {}
        }
        return;
    }
    match act {
        ConfirmAct::Hinweis => crate::nach_entsperren(),
        ConfirmAct::Daten => crate::daten::bestaetigt(),
        ConfirmAct::EigeneBankdaten => crate::daten::eigene_loeschen(),
        ConfirmAct::Logos => crate::daten::logos_loeschen(),
        ConfirmAct::Eingang(n, stand) => crate::eingang::speichern(n, stand),
        ConfirmAct::EingangWeg(n) => crate::eingang::verwerfen(&n),
        ConfirmAct::Entwurf(p) => crate::entwurf_handy::fortsetzen(p),
        ConfirmAct::EntwurfWeg(p) => crate::entwurf_handy::verwerfen(&p),
        ConfirmAct::GeraetWeg(id) => sync_android::geraet_entfernen(&id),
        ConfirmAct::SicherungenWeg(d) => crate::sicherungen::loeschen(&d),
        ConfirmAct::Discard => close_editor(),
        ConfirmAct::TypLoeschen(id) => crate::typen::loeschen_bestaetigt(&id),
        ConfirmAct::SchluesselWeg => crate::schluessel::entfernen_bestaetigt(),
        ConfirmAct::Autofill => call_void("openAutofillSettings"),
        ConfirmAct::Widget => crate::widget::anlegen(),
        ConfirmAct::Schritt => crate::schritt::starten(),
        ConfirmAct::DeleteForever(uuid) => {
            let r = with_st(|s| s.vault.as_mut().map(|v| v.delete_permanently(&uuid))).flatten().unwrap_or(Ok(()));
            after_change(r, None);
            refresh_trash();
        }
        ConfirmAct::EmptyTrash => {
            let r = with_st(|s| s.vault.as_mut().map(|v| v.empty_trash())).flatten().unwrap_or(Ok(()));
            after_change(r, Some(tr("trashEmpty")));
            refresh_trash();
        }
        ConfirmAct::Dissolve(uuid) => {
            let r = with_st(|s| s.vault.as_mut().map(|v| v.delete_folder(&uuid))).flatten().unwrap_or(Ok(()));
            with_st(|s| {
                s.fe = None;
                if s.cur_folder == uuid { s.cur_folder = s.folders.iter().find(|f| f.uuid == uuid).map(|f| f.parent.clone()).unwrap_or_default(); }
                s.w().set_screen(ss("list"));
            });
            after_change(r, Some(tr("andFolderDissolved")));
        }
    }
}

fn open_pick(title: &str, target: PickTarget, all: Vec<(PickRow, Option<String>)>, filterable: bool) {
    with_st(|s| {
        let w = s.w();
        let shown: Vec<usize> = (0..all.len()).collect();
        w.set_pick_title(ss(title));
        w.set_pick_items(model(all.iter().map(|(r, _)| r.clone()).collect()));
        w.set_pick_filterable(filterable);
        w.set_pick_filter(ss(""));
        w.set_pick_open(true);
        s.pick = Some(PickAct { target, all, shown });
    });
}

/// Einfache Zeile ohne Untertitel.
fn prow(title: &str, on: bool) -> PickRow { PickRow { title: ss(title), sub: ss(""), head: ss(""), on } }

/// Suchen in der Auswahlliste: Titel und Untertitel; Überschriften bleiben, wenn darunter etwas passt.
fn pick_filter(q: &str) {
    with_st(|s| {
        let Some(p) = s.pick.as_mut() else { return };
        let q = q.trim().to_lowercase();
        let hit = |r: &PickRow| r.title.to_lowercase().contains(&q) || r.sub.to_lowercase().contains(&q);
        let mut shown = vec![];
        let mut head: Option<usize> = None;
        for (i, (r, id)) in p.all.iter().enumerate() {
            if id.is_none() { head = Some(i); continue; }
            if q.is_empty() || hit(r) {
                if let Some(h) = head.take() { shown.push(h); }
                shown.push(i);
            }
        }
        p.shown = shown;
        let rows: Vec<PickRow> = p.shown.iter().map(|&i| p.all[i].0.clone()).collect();
        s.w().set_pick_items(model(rows));
    });
}

fn pick_chosen(i: usize) {
    let Some((target, id)) = with_st(|s| {
        let p = s.pick.as_ref()?;
        let k = *p.shown.get(i)?;
        // Überschrift angetippt: nichts tun
        let id = p.all[k].1.clone()?;
        s.w().set_pick_open(false);
        let p = s.pick.take()?;
        Some((p.target, id))
    }).flatten() else { return };
    match target {
        PickTarget::EdBank => {
            with_st(|s| { bank::bank_gewaehlt(s, &id); bank::vorbelegen(s, true, None); });
            ed_rebuild(true);
            ed_templates();
        }
        PickTarget::EdValue(key, bankliste) => {
            with_st(|s| { bank::wert_gewaehlt(s, &key, &id, bankliste); bank::vorbelegen(s, true, None); });
            ed_rebuild(true);
            ed_templates();
        }
        PickTarget::Provider => {
            with_st(|s| {
                if let Some(ed) = s.ed.as_mut() { ed.work.set("Provider", &id); ed.dirty = true; }
                bank::von_hand(s, "Provider", &id);
            });
            ed_rebuild(true);
        }
        PickTarget::FolderBank => fe_bank_chosen(&id),
        PickTarget::Schluessel => crate::schluessel::gewaehlt(&id),
        PickTarget::Move(uuid) => {
            let r = with_st(|s| s.vault.as_mut().map(|v| v.move_entry(&uuid, &id))).flatten().unwrap_or(Ok(()));
            let label = with_st(|s| if id.is_empty() { String::new() } else { folder_path(&s.folders, &id) }).unwrap_or_default();
            after_change(r, Some(if id.is_empty() { tr("andMovedToTop") } else { trf("andMovedTo", &[("label", &label)]) }));
        }
    }
}

/// Bankliste der Kartendesigns (für Ordnerlogos): „Kein Banklogo“ und alle Banken nach Namen.
fn bank_list(none_label: &str, cur: Option<&str>) -> Vec<(PickRow, Option<String>)> {
    let mut v = vec![(prow(none_label, cur.is_none_or(str::is_empty)), Some(String::new()))];
    let mut banks: Vec<(String, String)> = with_st(|s| s.tpl.banks.iter().map(|b| (b.id.clone(), crate::i18n::name(&b.name, crate::sprache::aktuell()))).collect()).unwrap_or_default();
    banks.sort_by_key(|b| b.1.to_lowercase());
    v.extend(banks.into_iter().map(|(id, name)| (prow(&name, cur == Some(id.as_str())), Some(id))));
    v
}

/// Ordnerauswahl: („“, „Ohne Ordner“) und alle Ordner mit Pfad; `skip` nimmt einen Ordner samt Unterordnern aus.
fn folder_choices(s: &St, top: &str, skip: Option<&str>) -> Vec<(String, String)> {
    let mut v = vec![(String::new(), top.to_string())];
    let mut rest = vec![];
    for f in &s.folders {
        if let Some(x) = skip { if f.uuid == x || s.is_below(&f.uuid, x) { continue; } }
        rest.push((f.uuid.clone(), folder_path(&s.folders, &f.uuid)));
    }
    rest.sort_by_key(|r| r.1.to_lowercase());
    v.extend(rest);
    v
}


// ---- Detailansicht: Favorit, Bearbeiten, Verschieben, Papierkorb --------------------------------

fn d_favorite() {
    let Some(uuid) = detail_uuid() else { return };
    let Some(mut e) = entry(&uuid) else { return };
    e.favorite = !e.favorite;
    let fav = e.favorite;
    let r = with_st(|s| s.vault.as_mut().map(|v| v.upsert(&e))).flatten().unwrap_or(Ok(()));
    after_change(r, Some(if fav { tr("andFavOn") } else { tr("andFavOff") }));
}

fn d_edit() {
    let Some(uuid) = detail_uuid() else { return };
    let Some(e) = entry(&uuid) else { return };
    open_editor(e, false);
}

fn d_move() {
    let Some(uuid) = detail_uuid() else { return };
    let Some(cur) = entry(&uuid).map(|e| e.folder) else { return };
    let all = with_st(|s| folder_choices(s, &tr("andNoFolderTop"), None)).unwrap_or_default();
    let rows = all.into_iter().map(|(id, l)| (prow(&l, id == cur), Some(id))).collect();
    open_pick(&tr("moveTo"), PickTarget::Move(uuid), rows, false);
}

/// Hotel-WLAN nach der Abreise u. Ä.: in den Archivordner verschieben (wird bei Bedarf angelegt).
fn d_archive() {
    let Some(uuid) = detail_uuid() else { return };
    let Some(e) = entry(&uuid) else { return };
    let r = with_st(|s| {
        let v = s.vault.as_mut()?;
        Some(ablauf::archive_target(v, &tr("archive")).and_then(|(ziel, name)| v.move_entry(&uuid, &ziel).map(|_| name)))
    }).flatten().unwrap_or_else(|| Ok(tr("archive")));
    let name = r.as_ref().cloned().unwrap_or_default();
    after_change(r.map(|_| ()), Some(trf("movedTo", &[("title", &untitled(&e.title)), ("folder", &name)])));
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
            let t = typ(v, &e.type_id);
            let when = e.moved.unwrap_or(e.modified).and_utc().with_timezone(&chrono::Local).format(&crate::mit_uhrzeit("%H:%M")).to_string();
            TrashItem { title: ss(untitled(&e.title)), sub: ss(trf("andTrashSub", &[("type", &type_name(&t)), ("when", &when)])), icon: ss(sym(&t.icon)) }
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
    ask(tr("andEmptyTrashQ"), trf("andEmptyTrashText", &[("n", &n.to_string())]), tr("deletePermanently"), true, ConfirmAct::EmptyTrash);
}

// ---- Ordner ------------------------------------------------------------------------------------

fn new_folder() {
    with_st(|s| {
        let parents = folder_choices(s, &tr("folderTop"), None);
        // Vorschlag: im gerade geöffneten Ordner anlegen
        let idx = parents.iter().position(|p| p.0 == s.cur_folder).unwrap_or(0);
        s.fe = Some(FolderEd { uuid: None, icon: String::new(), icon_png: None, parents: parents.iter().map(|p| p.0.clone()).collect() });
        let w = s.w();
        w.set_fe_new(true);
        w.set_fe_name(ss(""));
        w.set_fe_error(ss(""));
        w.set_fe_archive(false);
        w.set_fe_parents(smodel(parents.into_iter().map(|p| p.1).collect()));
        w.set_fe_parent_index(idx as i32);
    });
    fe_show_icon();
    with_st(|s| s.w().set_screen(ss("folder")));
}

/// Ordner bearbeiten: `p` = Zeile der Liste, negativ = der gerade geöffnete Ordner.
fn folder_edit(p: i32) {
    let ok = with_st(|s| {
        let k = if p < 0 { s.folders.iter().position(|f| f.uuid == s.cur_folder) }
            else { match s.visible.get(p as usize) { Some((Vis::Folder(k), _)) => Some(*k), _ => None } };
        let Some(k) = k else { return false };
        let f = s.folders[k].clone();
        let parents = folder_choices(s, &tr("folderTop"), Some(&f.uuid));
        let idx = parents.iter().position(|x| x.0 == f.parent).unwrap_or(0);
        let marked = s.vault.as_ref().is_some_and(|v| ablauf::folder_marked_archive(v, &f.uuid));
        s.fe = Some(FolderEd { uuid: Some(f.uuid.clone()), icon: f.icon.clone(), icon_png: f.icon_png.clone(), parents: parents.iter().map(|p| p.0.clone()).collect() });
        let w = s.w();
        w.set_fe_new(false);
        w.set_fe_name(ss(&f.name));
        w.set_fe_error(ss(""));
        w.set_fe_archive(marked);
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
            (img.unwrap_or_default(), true, trf(if has { "andBankLogoName" } else { "andBankLogoMissing" }, &[("name", &name)]))
        } else if fe.icon == "img" {
            let img = fe.icon_png.as_deref().and_then(|p| png_image(p, (36.0 * scale) as u32, (36.0 * scale) as u32)).map(Image::from_rgba8_premultiplied);
            (img.unwrap_or_default(), false, tr("andOwnImage"))
        } else if fe.icon.is_empty() {
            (Image::default(), false, tr("folderIconFolder"))
        } else {
            (Image::default(), false, tr("folderIcon"))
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

/// Eigenes Bild als Ordnersymbol wählen; weiter geht es in `image_picked`.
fn fe_bild() {
    ORDNERBILD.set(true);
    if !crate::bild_waehlen() { ORDNERBILD.set(false); flash(tr("andNoImagePicker")); }
}

fn fe_bank() {
    let cur = with_st(|s| s.fe.as_ref().and_then(|f| f.icon.strip_prefix("bank:").map(String::from))).flatten();
    // Banken ohne Logodatei bleiben wählbar; ihr Ordner zeigt dann das Ordnersymbol.
    let all = bank_list(&tr("andNoBankLogo"), cur.as_deref());
    open_pick(&tr("andChooseBankLogoTitle"), PickTarget::FolderBank, all, true);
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
    if name.is_empty() { w.set_fe_error(ss(tr("andNameRequired"))); return; }
    let (uuid, icon, png) = fe;
    let archive = w.get_fe_archive();
    // Ein eigenes Bild (vom PC) bleibt nur, solange das Symbol „img“ ist; Banklogos speichert die PC-App nicht als Gruppenbild.
    let png = if icon == "img" { png } else { None };
    let r = with_st(|s| s.vault.as_mut().map(|v| {
        let id = match &uuid {
            Some(u) => v.update_folder(u, &name, &parent, &icon, png.clone()).map(|_| u.clone()),
            None => v.create_folder(&name, &parent, &icon, png.clone()),
        }?;
        // Schalter „Archivordner“ (wie am PC in den Meta-Daten des Tresors)
        if ablauf::folder_marked_archive(v, &id) != archive {
            ablauf::set_folder_archive(v, &id, archive);
            v.save_if_dirty()?;
        }
        Ok(())
    })).flatten().unwrap_or(Ok(()));
    if r.is_ok() { with_st(|s| { s.fe = None; s.w().set_screen(ss("list")); }); }
    after_change(r, Some(trf(if uuid.is_some() { "andFolderSaved" } else { "andFolderCreated" }, &[("name", &name)])));
}

fn fe_dissolve() {
    let Some((uuid, name)) = with_st(|s| { let u = s.fe.as_ref()?.uuid.clone()?; Some((u, s.w().get_fe_name().to_string())) }).flatten() else { return };
    ask(tr("andDissolveQ"), trf("andDissolveText", &[("name", &name)]),
        tr("andDissolve"), true, ConfirmAct::Dissolve(uuid));
}

// ---- Neuer Eintrag: Typauswahl -----------------------------------------------------------------

/// Kartentypen zur Auswahl: die alte „Debitkarte“ nur, wenn sie gerade gewählt ist (wie am PC).
fn type_choices(v: &vault::Vault, cur: &str) -> Vec<CardType> {
    v.types().into_iter().filter(|t| t.id != "debit_card" || t.id == cur).collect()
}

fn new_entry() {
    with_st(|s| {
        let Some(v) = s.vault.as_ref() else { return };
        let items: Vec<TypeItem> = type_choices(v, "").iter().map(|t| TypeItem { name: ss(type_name(t)), icon: ss(sym(&t.icon)) }).collect();
        let w = s.w();
        w.set_nt_types(model(items));
        w.set_screen(ss("newtype"));
    });
}

fn nt_pick(i: usize) {
    let Some(work) = with_st(|s| {
        let folder = s.cur_folder.clone();
        let v = s.vault.as_mut()?;
        let t = type_choices(v, "").get(i).cloned()?;
        let mut e = v.new_entry(&t.id);
        // Im geöffneten Ordner anlegen; Bankkarten bekommen den Tag des Typs (Kategorie „Bankkarten“).
        e.folder = folder;
        if let Some(tag) = t.new_tag.clone().filter(|x| !x.is_empty()) { if !e.tags.contains(&tag) { e.tags.push(tag); } }
        Some(e)
    }).flatten() else { return };
    open_editor(work, true);
}


// ---- Editor ------------------------------------------------------------------------------------

pub(crate) fn open_editor(work: Entry, is_new: bool) {
    with_st(|s| {
        let custom = types::parse_extra_fields(work.values.get(EXTRA_FIELDS_KEY).map(String::as_str));
        let t = s.vault.as_ref().map(|v| typ(v, &work.type_id));
        let daten = bank::daten(s);
        let land = bank::land(s);
        let bm = t.as_ref().map(|t| bank::bm_neu(&daten, land.as_deref(), &work, t, is_new)).unwrap_or_default();
        let mut ed = Ed { is_new, title: work.title.clone(), basis: work.clone(), work, custom, bank: None, bank_manual: false, bm, from_mrz: HashSet::new(), from_qr: HashSet::new(),
                          from_chip: HashSet::new(), uebernahme: None, pending: vec![], removed: vec![],
                          dirty: false, back: false, more: false, revealed: HashSet::new(), rows: vec![], tpl: vec![], gen_target: None, folder_ids: vec![],
                          type_map: vec![], bild_fuer: None, visa_ids: vec![], totp_row: false };
        let folders = folder_choices(s, &tr("andNoFolderTop"), None);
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
        w.set_ed_mrz_show(false);
        w.set_gen_open(false);
        w.set_af_open(false);
        s.ed = Some(ed);
        bank::vorbelegen(s, false, None);
    });
    ed_rebuild(true);
    ed_templates();
    with_st(|s| s.w().set_screen(ss("editor")));
}

pub fn ed_type(s: &St) -> CardType {
    let ed = s.ed.as_ref().unwrap();
    s.vault.as_ref().map(|v| typ(v, &ed.work.type_id)).unwrap_or_else(|| types::builtin_type("login").cloned().unwrap())
}

pub fn ed_design(s: &St) -> CardDesign {
    let ed = s.ed.as_ref().unwrap();
    ed.work.design.clone().unwrap_or_else(|| design_of(s, &ed.work, &ed_type(s)))
}

fn auto_title(s: &St) -> String {
    let ed = s.ed.as_ref().unwrap();
    let name = vorbelegung::kartenname(ed.work.get("Issuer").unwrap_or(""), ed.work.get("Product").unwrap_or(""));
    if !name.is_empty() { return name; }
    if crate::esta::ist_esta(&ed.work) { return "ESTA USA".into(); }
    let t = ed_type(s);
    let pan = templates::digits(ed.work.get("Card Number").unwrap_or(""));
    if pan.len() >= 4 { return format!("{} {}", type_name(&t), card::mask_pan(&pan)); }
    if t.id == "wifi" { if let Some(n) = ed.work.get("SSID").filter(|n| !n.trim().is_empty()) { return n.to_string(); } }
    type_name(&t)
}

/// Reihenfolge der Bezahldienste: die des eigenen Landes und die allgemein genutzten zuerst (wie am PC).
fn provider_order(land: Option<&str>, opts: &[String]) -> Vec<String> {
    let land = land.unwrap_or_default().to_uppercase();
    let land_eigen: &[&str] = match land.as_str() {
        "PE" => &["yape", "plin", "bim", "tunki"], "BR" => &["pix", "mercadopago"], "CO" => &["nequi", "daviplata"], "MX" => &["codi", "mercadopago"],
        "AR" | "CL" | "UY" => &["mercadopago"], "ES" => &["bizum"], "PT" => &["mbway"], "CH" => &["twint"], "SE" => &["swish"],
        "NO" | "DK" | "FI" => &["vipps"], "DE" | "FR" | "BE" | "NL" | "LU" | "AT" => &["wero"], "US" => &["zelle", "venmo", "cashapp"],
        "IN" => &["upi"], "CN" => &["alipay", "wechatpay"], _ => &[],
    };
    let allgemein = ["paypal", "wise", "revolut"];
    let region: &[&str] = match land.as_str() {
        "PE" | "BR" | "CO" | "MX" | "AR" | "CL" | "UY" | "EC" | "BO" => &["yape", "plin", "bim", "tunki", "pix", "mercadopago", "nequi", "daviplata", "codi"],
        "US" | "CA" => &["zelle", "venmo", "cashapp"],
        "IN" | "CN" => &["upi", "alipay", "wechatpay"],
        _ => &["wero", "bizum", "mbway", "twint", "swish", "vipps"],
    };
    let mut out: Vec<String> = vec![];
    for id in land_eigen.iter().chain(allgemein.iter()).chain(region.iter()) {
        if opts.iter().any(|o| o == id) && !out.iter().any(|o| o == id) { out.push(id.to_string()); }
    }
    for o in opts { if o != "other" && !out.contains(o) { out.push(o.clone()); } }
    if opts.iter().any(|o| o == "other") { out.push("other".into()); }
    out
}

/// Anbieterauswahl der Bezahldienste: eigene Region zuerst, je Anbieter die Felder, die er braucht.
fn pv_open() {
    let rows = with_st(|s| {
        let t = ed_type(s);
        let cur = s.ed.as_ref()?.work.get("Provider").unwrap_or("").to_string();
        let land = bank::land(s);
        let opts: Vec<String> = doks::PAYMENT_PROVIDERS.iter().map(|p| p.0.to_string()).collect();
        let order = provider_order(land.as_deref(), &opts);
        let mut regions: Vec<(&str, &[&str])> = PROVIDER_REGIONS.to_vec();
        regions.sort_by_key(|(_, ids)| ids.iter().filter_map(|id| order.iter().position(|o| o == id)).min().unwrap_or(99));
        let felder = |id: &str| -> String {
            provider_fields(id).iter().filter_map(|k| t.field(k)).map(field_label).collect::<Vec<_>>().join(", ")
        };
        let zeile = |id: &str| {
            let name = doks::provider(id).map(|p| p.1.to_string()).unwrap_or_else(|| tr("provider_other"));
            (PickRow { title: ss(name), sub: ss(felder(id)), head: ss(""), on: id == cur }, Some(id.to_string()))
        };
        let head = |k: &str| (PickRow { title: ss(""), sub: ss(""), head: ss(tr(k)), on: false }, None);
        let mut rows = vec![head("providersCommon")];
        let n_top = if land.is_some() { 5 } else { 3 };
        for id in order.iter().filter(|id| *id != "other").take(n_top) { rows.push(zeile(id)); }
        for (k, ids) in regions {
            let mut ids: Vec<&str> = ids.to_vec();
            ids.sort_by_key(|id| order.iter().position(|o| o == id).unwrap_or(99));
            rows.push(head(k));
            for id in ids { rows.push(zeile(id)); }
        }
        rows.push(head("providerOwn"));
        rows.push(zeile("other"));
        Some(rows)
    }).flatten();
    if let Some(rows) = rows { open_pick(&tr("providerChoose"), PickTarget::Provider, rows, true); }
}

/// Feldliste des Editors; `full` baut das Modell neu, sonst werden nur geänderte Zeilen ersetzt
/// (der gerade getippte Text bleibt stehen) – wie ed_rebuild am PC.
pub fn ed_rebuild(full: bool) {
    with_st(|s| { rebuild(s, full, &HashSet::new()); crate::gestalt::zeigen(s); if full { crate::anhang::zeigen(s); } });
    ed_preview();
}

/// `neu`: von Cardfold gefüllte Felder, deren Wert auch ins Eingabefeld gehört.
fn rebuild(s: &mut St, full: bool, neu: &HashSet<String>) {
    if s.ed.is_none() || s.vault.is_none() { return; }
    let t = ed_type(s);
    let w = s.w();
    let land = bank::land(s);
    let mut rows: Vec<EdRow> = vec![];
    // Bezahldienste: nur die Felder des gewählten Anbieters (Pix-Schlüssel nur bei Pix, Name nur bei „Eigener Anbieter“).
    let anbieter = s.ed.as_ref().unwrap().work.get("Provider").unwrap_or("").to_string();
    let kennung = provider_fields(&anbieter);
    let passt = |f: &FieldDef| t.id != "payment_service" || match f.key.as_str() {
        "Provider Name" => anbieter == "other",
        k if PROVIDER_ID_FIELDS.contains(&k) => kennung.contains(&k),
        _ => true,
    };
    // Reisepass: das frühere Textfeld „Eingetragene Visa“ nur noch, wenn darin etwas steht (sonst Visa-Tabelle)
    let visas_leer = s.ed.as_ref().unwrap().work.get("Visas").is_none_or(|v| v.trim().is_empty());
    let passt = |f: &FieldDef| passt(f) && !(f.key == "Visas" && visas_leer) && crate::esta::feld_passt(&f.key, &s.ed.as_ref().unwrap().work);
    // WLAN: Benutzername, EAP-Verfahren usw. nur bei Firmennetzen (oder wenn schon etwas darin steht) – wie am PC
    let wl_firma = crate::doks::wifi_enterprise(s.ed.as_ref().unwrap().work.get("WiFi Security").unwrap_or(""));
    let wl_gefuellt = |k: &str| s.ed.as_ref().unwrap().work.get(k).is_some_and(|v| !v.trim().is_empty());
    let passt = |f: &FieldDef| passt(f) && (t.id != "wifi" || !crate::doks::WIFI_EAP_FIELDS.contains(&f.key.as_str()) || wl_firma || wl_gefuellt(&f.key));
    // Reihenfolge des Kartentyps, auch bei Zahlkarten (5.10); die Bezeichnung hinter dem Produkt.
    rows.extend(ed_rows_of_type(&t, &passt));
    for r in rows.iter_mut() {
        if let EdRow::Field(f, _) = r { if t.id == "payment_service" && f.key == "Provider" { f.options = provider_order(land.as_deref(), &f.options); } }
        if let EdRow::Field(f, _) = r {
            if t.id == "frequent_flyer" {
                let prog = s.ed.as_ref().and_then(|ed| ed.work.get("Program")).map(String::from);
                if let Some(o) = crate::vielflieger::optionen(&f.key, prog.as_deref()) { f.options = o; }
            }
        }
    }
    // Kartendesign (Vorlagen, Schrift) für Karten, die Cardfold selbst zeichnet – vor den Notizen
    if t.show_as_card && !crate::gemeinsam::sonderkarte(&t.id) {
        let at = rows.iter().position(|r| matches!(r, EdRow::Field(f, _) if f.key == "Notes")).unwrap_or(rows.len());
        rows.insert(at, EdRow::Design);
    } else if crate::gestalt::mit_flaeche(&t.id) {
        let at = rows.iter().position(|r| matches!(r, EdRow::Field(f, _) if f.key == "Notes")).unwrap_or(rows.len());
        rows.insert(at, EdRow::Flaeche);
    }
    {
        let ed = s.ed.as_ref().unwrap();
        let type_keys: HashSet<&str> = t.fields.iter().map(|f| f.key.as_str()).collect();
        let mut known: HashSet<String> = type_keys.iter().map(|x| x.to_string()).collect();
        for f in &ed.custom { if !type_keys.contains(f.key.as_str()) { known.insert(f.key.clone()); rows.push(EdRow::Field(f.clone(), true)); } }
        // Passkey-Felder erscheinen nicht in der Form; sie bleiben im Eintrag und werden unverändert gespeichert.
        let mut orphans: Vec<&str> = ed.work.values.keys().map(String::as_str).filter(|k| !INTERNAL_KEYS.contains(k) && !known.contains(*k) && !crate::types::hidden_field(k)).collect();
        // „Zwei-Faktor-Code einrichten“: Zeile für das Geheimnis, auch solange sie noch leer ist
        if ed.totp_row && !orphans.contains(&crate::totp::KEY_OTP) && !known.contains(crate::totp::KEY_OTP) { orphans.push(crate::totp::KEY_OTP); }
        orphans.sort();
        for k in orphans { rows.push(EdRow::Field(crate::types::orphan_field_of(k, ed.work.protected.contains(k)), true)); }
        w.set_ed_can_address(type_keys.contains("URL") && !ed.work.values.iter().any(|(k, v)| adressen::ist_weitere(k) && v.is_empty()));
        w.set_ed_can_totp(!ed.totp_row && !ed.work.values.keys().any(|k| crate::totp::is_otp_key(k)));
    }
    rows.push(EdRow::Add);
    // Zusatzangaben der Bankdaten vorab (brauchen den ganzen Zustand)
    let keys: Vec<String> = rows.iter().filter_map(|r| match r { EdRow::Field(f, _) => Some(f.key.clone()), _ => None }).collect();
    let mut zus: HashMap<String, bank::Zusatz> = HashMap::new();
    for k in keys { let z = bank::zusatz(s, &t, &k); zus.insert(k, z); }
    let erkannt = bank::erkannt(s);
    let daten = bank::daten(s);
    // Einträge des Tresors nur, wenn ein Feld einen KeePass-Verweis oder Platzhalter enthalten könnte
    let alle = if s.ed.as_ref().is_some_and(|ed| ed.work.values.values().any(|v| v.contains('{'))) { s.vault.as_mut().map(|v| v.entries().0).unwrap_or_default() } else { vec![] };

    let ed = s.ed.as_ref().unwrap();
    // Ausweise, Pässe, Visa: Nummern wie auf dem Dokument (aus dessen Vorlage), auf dem Handy einspaltig (14.13)
    let nummern = crate::gemeinsam::feldnummern(&t, &ed.work);
    let mut out = vec![];
    let mut last_group = String::new();
    let mut custom_header = false;
    for r in &rows {
        let mut header = String::new();
        let mut ef = EField { key: ss(""), label: ss(""), kind: ss(""), value: ss(""), options: smodel(vec![]), idx: 0, secret: false, revealed: false,
                              header: ss(""), error: ss(""), hint: ss(""), custom: false, generator: false,
                              note: ss(""), warn: false, choose: ss(""), list: 0, badge: ss(""), reset: false, scan: ss(""), oncard: -1 };
        match r {
            EdRow::Title => { ef.kind = ss("_title"); ef.label = ss(tr(if t.is_payment_card { "cardName" } else { "field_title" })); }
            EdRow::Design => { ef.kind = ss("_design"); header = tr("design"); }
            EdRow::Flaeche => { ef.kind = ss("_flaeche"); header = tr("design"); }
            EdRow::Add => { ef.kind = ss("_add"); if !custom_header { header = tr("customFields"); } }
            EdRow::Field(f, custom) => {
                if t.id == "general_card" && !matches!(f.key.as_str(), "Notes" | "Barcode Value" | "Barcode Format") {
                    ef.oncard = if crate::types::general_layout(ed.work.get(crate::types::F_LAYOUT)).0.contains(&f.key) { 0 } else { 1 };
                }
                if *custom { if !custom_header { header = tr("customFields"); custom_header = true; } }
                else if f.group != last_group {
                    // Überschrift je Gruppe (nicht vor der ersten Gruppe der Zahlkarten, dort steht die Nummer oben)
                    if !last_group.is_empty() || !t.is_payment_card { header = t_or(&format!("group_{}", f.group), &f.group); }
                    last_group = f.group.clone();
                }
                let v = ed.work.get(&f.key).unwrap_or("").to_string();
                let gefuellt = !v.is_empty();
                let marke = if ed.from_chip.contains(&f.key) && gefuellt { "badgeFromChip" } else if ed.from_mrz.contains(&f.key) && gefuellt { "badgeFromMrz" } else if ed.from_qr.contains(&f.key) && gefuellt { if crate::codekarte::ist_codekarte(&t.id) { "badgeFromCode" } else { "badgeFromQr" } } else { ed.bm.marke(&ed.work, &f.key) };
                if !marke.is_empty() { ef.badge = ss(tr(marke)); }
                ef.reset = ed.bm.herkunft.zurueck(&ed.work, &f.key).is_some();
                ef.key = ss(&f.key);
                // Nummern wie auf dem Dokument (Pass: 1. Name … 7. Behörde; Führerschein: 4a, 4b …)
                ef.label = ss(crate::gemeinsam::nummeriert(&nummern, &f.key, &field_label(f)));
                ef.custom = *custom;
                let kind = match f.kind.as_str() { "select" | "boolean" | "multiline" => f.kind.as_str(), "secret" | "password" | "username" | "bic" | "select_free" => "text", "link" => "url", k => k };
                if f.kind == "select_free" && !f.options.is_empty() { ef.list = 2; }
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
                        let erk = daten.netz(&d).map(|n| trf("networkDetected", &[("network", &network_label(&n))]));
                        match bankdaten::pruefziffer(&d) {
                            Some(false) => ef.error = ss(tr("luhnInvalid")),
                            Some(true) => ef.hint = ss([Some(tr("luhnValid")), erk].into_iter().flatten().collect::<Vec<_>>().join(" · ")),
                            None => ef.hint = ss(erk.filter(|_| !d.is_empty()).unwrap_or_default()),
                        }
                    }
                    "expiry" => {
                        ef.value = ss(&v);
                        if !v.trim().is_empty() && v.trim().len() >= 4 && templates::normalize_expiry(&v).is_none() { ef.error = ss(tr("invalidExpiry")); }
                    }
                    "date" => {
                        ef.value = ss(&v);
                        // Hilfe nur, solange das Datum noch nicht in der Form TT.MM.JJJJ steht
                        if ablauf::normalize_date(&v, &f.key).as_deref() != Some(v.as_str()) { ef.hint = ss(tr("dateTypeHint")); }
                    }
                    _ => ef.value = ss(&v),
                }
                let z = zus.get(&f.key);
                if t.is_payment_card && f.key == "Issuer" && !erkannt.is_empty() { ef.hint = ss(&erkannt); }
                if let Some(z) = z {
                    ef.note = ss(&z.note);
                    ef.warn = z.warn;
                    ef.choose = ss(&z.choose);
                    ef.list = ef.list.max(z.list);
                }
                if t.id == "payment_service" && f.key == "Provider" { ef.list = 3; }
                // Ausweise: „Land/Vorlage“ aus den Ländern mit eigener Vorlage, freie Eingabe bleibt möglich
                if doks::is_special(&t.id) && f.key == "Issuing State" { ef.list = 2; ef.label = ss(tr("countryTemplate")); }
                // QR-Code mit der Kamera scannen oder aus einem Bild (Bildschirmfoto) lesen
                if (t.id == "wifi" && f.key == "SSID") || (t.id == "payment_service" && f.key == "Receive QR") || (t.id == "frequent_flyer" && f.key == "Barcode Value") { ef.choose = ss(tr("qrFromImage")); ef.scan = kamera_text("qrCamera"); }
                // Kunden- und Mitgliedskarten: Code scannen bzw. aus Bild lesen, EAN-/UPC-Prüfziffer prüfen
                if crate::codekarte::ist_codekarte(&t.id) && f.key == "Barcode Value" {
                    ef.choose = ss(tr("codeFromImage"));
                    ef.scan = kamera_text("codeCamera");
                    let fmt = ed.work.get("Barcode Format").unwrap_or("qr");
                    if !v.trim().is_empty() && fmt != "none" && !crate::codekarte::abspielbar(fmt, &v) {
                        ef.error = ss(if !crate::strichcode::pruefziffer_ok(fmt, &v) { tr("codeCheckDigit") }
                            else { trf("codeNotEncodable", &[("format", crate::strichcode::format_name(fmt))]) });
                    }
                }
                if crate::codekarte::ist_codekarte(&t.id) && f.key == "Brand Color" { ef.hint = ss(tr("brandColorHint")); }
                // Zwei-Faktor-Geheimnis: Eingabe prüfen, aktuellen Code als Bestätigung, QR-Code per Kamera oder Bild
                if f.key == crate::totp::KEY_OTP {
                    ef.kind = ss("otp");
                    ef.choose = ss(tr("totpQrHandy"));
                    ef.scan = kamera_text("qrCamera");
                    if v.trim().is_empty() { ef.note = ss(tr("totpNote")); }
                    else {
                        match crate::totp::parse_input(&v) {
                            Some(tp) => ef.hint = ss(trf("totpCurrent", &[("code", &crate::totp::group(&tp.code()))])),
                            None => ef.error = ss(tr(if crate::totp::is_migration(&v) { "totpMigration" } else { "totpInvalid" })),
                        }
                    }
                }
                // KeePass-Feldverweis: im Feld steht der Rohtext, darunter, worauf er zeigt (wie am PC)
                if v.contains('{') && ef.hint.is_empty() {
                    let b = crate::verweise::aufloesen_mit_bericht(&alle, &ed.work, &v).1;
                    if b.ist_verweis() { ef.hint = ss(b.text(&|k| tr(k), &|k, a| trf(k, a))); }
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
                let gefuellt = matches!(&rows[i], EdRow::Field(f, _) if neu.contains(&f.key));
                // Den gerade getippten Text nicht überschreiben: nur Zusatzangaben vergleichen.
                if old.error != r.error || old.hint != r.hint || old.idx != r.idx || old.revealed != r.revealed || old.label != r.label || old.kind != r.kind
                    || old.note != r.note || old.warn != r.warn || old.choose != r.choose || old.list != r.list || old.badge != r.badge || old.reset != r.reset || gefuellt
                    || (old.kind == "select" && old.value != r.value) {
                    let mut n = r;
                    if n.kind != "select" && n.kind != "boolean" && !gefuellt { n.value = old.value.clone(); }
                    m.set_row_data(i, n);
                }
            }
        }
    }
    // Kopfzeilen; die alte „Debitkarte“ nur, wenn sie gewählt ist (Kredit/Debit steht im Feld Kartenart).
    let types = type_choices(s.vault.as_ref().unwrap(), &t.id);
    w.set_ed_types(smodel(types.iter().map(type_name).collect()));
    w.set_ed_type_index(types.iter().position(|x| x.id == t.id).map_or(-1, |i| i as i32));
    w.set_ed_show_card(t.show_as_card);
    w.set_ed_is_doc(matches!(t.id.as_str(), "identity_card" | "passport" | "visa"));
    w.set_ed_can_esta(t.id == "visa");
    // Foto der Datenseite (Visum: der Visumseite) als verschlüsselter Anhang (14.17)
    w.set_ed_code_photo(ss(if crate::codekarte::ist_codekarte(&t.id) { tr("codePhoto") } else { String::new() }));
    w.set_ed_page_photo(ss(match t.id.as_str() { "visa" => tr("visaPagePhoto"), "identity_card" | "passport" => tr("docPagePhoto"), _ => String::new() }));
    // „Chip lesen“: nur Reisepässe (auch Dienst- und Diplomatenpass) und nur mit NFC im Gerät
    let doktyp = s.ed.as_ref().and_then(|e| e.work.get("Document Type")).map(String::from);
    // Ohne NFC liest ein gekoppeltes Handy.
    let nfc = crate::einlesen::nfc_zustand() > 0;
    w.set_ed_chip_show(crate::einlesen::chip_moeglich(&t.id, doktyp.as_deref()) && (nfc || crate::chip_handy::fern_moeglich(s)));
    w.set_ed_chip_fern(!nfc);
    w.set_ed_title_hint(ss(auto_title(s)));
    let erk = if t.is_payment_card && !erkannt.is_empty() {
        let ed = s.ed.as_ref().unwrap();
        let was: Vec<&str> = ["Issuer", "Product"].iter().filter_map(|k| ed.work.get(k)).filter(|v| !v.trim().is_empty()).collect();
        if was.is_empty() { String::new() } else { trf("recognizedFrom", &[("what", &was.join(" · "))]) }
    } else { String::new() };
    w.set_ed_recognized(ss(erk));
    let d = ed_design(s);
    w.set_ed_style_index(if d.text_style == TextStyleKind::Embossed { 0 } else { 1 });
    w.set_ed_style_note(ss(match s.cfg.style() {
        Some(st) => trf("textStyleGlobalActive", &[("style", &tr(if st == TextStyleKind::Embossed { "textStyleEmbossed" } else { "textStylePrinted" }))]),
        None => String::new(),
    }));
    // Reisepass: Visa-Tabelle mit „Visum eintragen“ und Foto der Visumseite (14.6)
    let pass = crate::gemeinsam::ist_pass(&t, &s.ed.as_ref().unwrap().work);
    let nr = s.ed.as_ref().unwrap().work.get("Document Number").unwrap_or("").to_string();
    let (visa_rows, visa_ids) = if pass {
        let live = s.vault.as_mut().unwrap().entries().0;
        let v = s.vault.as_ref().unwrap();
        let archive = s.archive();
        let z = crate::gemeinsam::visa_zeilen(&live, &nr, crate::sprache::aktuell());
        let rows: Vec<VisaRow> = z.iter().map(|(z, x)| {
            let warn = if z.abgelaufen { String::new() } else { ablauf::badge(x, ablauf::status(&s.cfg, &typ(v, &x.type_id), x, &archive)) };
            crate::visa_row(z, warn)
        }).collect();
        (rows, z.iter().map(|(z, _)| z.uuid.clone()).collect())
    } else { (vec![], vec![]) };
    w.set_ed_visa_show(pass);
    w.set_ed_visas(model(visa_rows));
    let ed = s.ed.as_mut().unwrap();
    w.set_ed_more(ed.more);
    ed.type_map = types.iter().map(|t| t.id.clone()).collect();
    ed.rows = rows;
    ed.visa_ids = visa_ids;
}

/// Feldzeilen des Editors in der Reihenfolge des Kartentyps (auch bei Zahlkarten), mit der Bezeichnung an ihrem
/// Platz: bei Zahlkarten hinter dem Produkt, aus dem sie entsteht (sonst hinter Bank bzw. Nummer), sonst vorn
/// (wie `ed_rows_of_type` am PC, 5.10).
pub fn ed_rows_of_type(t: &CardType, passt: &dyn Fn(&FieldDef) -> bool) -> Vec<EdRow> {
    let mut rows = vec![];
    for g in types::group_order(&t.fields) {
        for f in t.fields.iter().filter(|f| f.group == g && !INTERNAL_KEYS.contains(&f.key.as_str()) && passt(f)) {
            rows.push(EdRow::Field(f.clone(), false));
        }
    }
    rows.insert(title_position(t, &rows), EdRow::Title);
    rows
}

/// Platz der Bezeichnung in der Feldliste des Editors.
fn title_position(t: &CardType, rows: &[EdRow]) -> usize {
    if !t.is_payment_card { return 0; }
    ["Product", "Issuer", "Card Number"].iter()
        .find_map(|k| rows.iter().position(|r| matches!(r, EdRow::Field(f, _) if f.key == *k)))
        .map(|i| i + 1).unwrap_or(0)
}

/// Kartenvorschau im Editor (unmaskiert, wie die Detailansicht), im Hintergrund gezeichnet; dazu die MRZ.
fn ed_preview() {
    ed_mrz();
    let Some(job) = with_st(|s| {
        if s.ed.is_none() || s.vault.is_none() { return None; }
        let t = ed_type(s);
        if !t.show_as_card { return None; }
        let ed = s.ed.as_ref().unwrap();
        let d = ed_design(s);
        // Vorgemerkte Anhänge (Lichtbild aus dem Chip) schon in der Vorschau zeigen
        let bild = sonder::bild(s.vault.as_ref(), &s.data_dir.join("logos"), &d, &ed.work, &t, ed.back, false, false, s.cfg.style(), &ed.pending);
        let w = s.w();
        let scale = w.window().scale_factor();
        let px = ((w.window().size().width as f32 - 32.0 * scale).min(400.0 * scale)).max(64.0) as f64;
        w.set_ed_portrait(bild.portrait);
        s.ed_gen += 1;
        Some((s.ed_gen, bild, px))
    }).flatten() else { return };
    let (g, bild, px) = job;
    std::thread::spawn(move || {
        // Hochformat: so hoch wie die Vorschaufläche (80 % der Breite), Querformat: volle Breite.
        let px = if bild.portrait { px * 0.8 * card::ASPECT } else { px };
        let Some(buf) = bild.raster(px) else { return };
        let _ = slint::invoke_from_event_loop(move || {
            with_st(|s| { if s.ed_gen == g && s.ed.is_some() { s.w().set_ed_preview(Image::from_rgba8_premultiplied(buf)); } });
        });
    });
}

/// Ausweise und Pässe: MRZ beim Tippen mitrechnen und mit grün markierten Prüfziffern zeigen.
fn ed_mrz() {
    with_st(|s| {
        let Some(ed) = s.ed.as_ref() else { return };
        let t = ed_type(s);
        let lines = match doks::doc_kind(&t.id, ed.work.get("Document Type")) {
            Some(k) => { let get = |key: &str| ed.work.get(key).map(String::from); doks::mrz_lines(k, &doks::Values { get: &get }) }
            None => vec![],
        };
        let w = s.w();
        let dark = w.get_dark();
        match sonder::mrz_image(&lines, dark, w.window().scale_factor()) {
            Some((img, ratio)) => { w.set_ed_mrz(img); w.set_ed_mrz_ratio(ratio); w.set_ed_mrz_show(true); }
            None => w.set_ed_mrz_show(false),
        }
    });
}

/// Vorlagen im Editor: Vorschläge zur Bank bzw. Grundmuster, mit „Weitere“ alle Banken (wie ed_templates am PC).
/// Fehlende Bilder werden im Hintergrund gezeichnet und nachgereicht.
fn ed_templates() {
    let Some((jobs, style, px)) = with_st(|s| {
        let ed = s.ed.as_ref()?;
        let t = ed_type(s);
        if !t.show_as_card || crate::gemeinsam::sonderkarte(&t.id) { s.tpl_model.set_vec(vec![]); return None; }
        let face = { let mut f = face_of(&ed.work, &t, true); if f.number.is_none() { f.number = Some("4111111111111111".into()); f.masked = true; } f };
        let bank = ed.bank.as_deref().and_then(|b| s.tpl.bank(b));
        let mut list: Vec<(CardDesign, String, String, card::Face)> = vec![];
        let head = match bank { Some(b) => trf("andSuggestionsFor", &[("name", &crate::i18n::name(&b.name, crate::sprache::aktuell()))]), None => tr("design_suggestions") };
        if let Some(b) = bank {
            for (i, p) in b.products.iter().enumerate() {
                let f = card::Face { issuer: Some(b.name.clone()), product: Some(p.product.clone()), network: p.network.clone().or(face.network.clone()), ..face.clone() };
                list.push((p.design.clone(), p.product.clone(), if i == 0 { head.clone() } else { String::new() }, f));
            }
        } else {
            for (i, d) in s.tpl.base.iter().enumerate() { list.push((d.clone(), crate::i18n::name(&d.name, crate::sprache::aktuell()), if i == 0 { head.clone() } else { String::new() }, face.clone())); }
        }
        if ed.more {
            if bank.is_some() {
                for (i, d) in s.tpl.base.iter().enumerate() { list.push((d.clone(), crate::i18n::name(&d.name, crate::sprache::aktuell()), if i == 0 { tr("design_basePatterns") } else { String::new() }, face.clone())); }
            }
            for b in s.tpl.weitere(ed.bank.as_deref(), crate::bank::land(s).as_deref()) {
                for (i, p) in b.products.iter().enumerate() {
                    let f = card::Face { issuer: Some(b.name.clone()), product: Some(p.product.clone()), network: p.network.clone().or(face.network.clone()), ..face.clone() };
                    let land = t_or(&format!("design_country_{}", b.country), &b.country);
                    list.push((p.design.clone(), p.product.clone(), if i == 0 { format!("{land} · {}", crate::i18n::name(&b.name, crate::sprache::aktuell())) } else { String::new() }, f));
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
    let Some((neu, bank_neu)) = with_st(|s| {
        let f = ed_field_def(s, i)?;
        let ed = s.ed.as_mut().unwrap();
        ed.dirty = true;
        if f.kind == "pan" { ed.work.set(&f.key, &templates::digits(&text)); }
        else if matches!(f.kind.as_str(), "iban" | "bic") { ed.work.set(&f.key, &crate::klickfeld::reiner_wert(&f.kind, &f.key, &text)); }
        else {
            let v = match f.kind.as_str() { "expiry" | "date" => text.trim().to_string(), _ => text.clone() };
            // Die Zeile einer weiteren Adresse bleibt beim Leeren stehen; `ed_save` entfernt leere.
            if adressen::ist_weitere(&f.key) { ed.work.values.insert(f.key.clone(), v); } else { ed.work.set(&f.key, &v); }
        }
        bank::von_hand(s, &f.key, &text);
        // Das Modell muss zeigen, was im Feld steht. Sonst bliebe das Feld leer, wenn Cardfold
        // später denselben Wert wie vor dem Löschen wieder einträgt (keine Änderung im Modell).
        if vorbelegung::VERWALTET.contains(&f.key.as_str()) {
            let m = s.w().get_ed_fields();
            if let Some(mut r) = m.row_data(i) { r.value = ss(&text); m.set_row_data(i, r); }
        }
        let r = match f.key.as_str() { "Card Number" | "Issuer" | "Product" => bank::vorbelegen(s, true, Some(&f.key)), _ => Default::default() };
        rebuild(s, false, &r.0);
        Some(r)
    }).flatten() else { return };
    let _ = neu;
    ed_preview();
    if bank_neu { ed_templates(); }
}

/// Datumsfeld verlassen: 12081984 bzw. 120884 → 12.08.1984.
fn ed_field_left(i: usize) {
    let ok = with_st(|s| {
        let Some(f) = ed_field_def(s, i) else { return false };
        let Some(ed) = s.ed.as_mut() else { return false };
        let Some(n) = ed.work.get(&f.key).and_then(|v| ablauf::normalize_date(v, &f.key)) else { return false };
        if ed.work.get(&f.key) == Some(n.as_str()) { return false; }
        ed.work.set(&f.key, &n);
        ed.dirty = true;
        let mut neu = HashSet::new();
        neu.insert(f.key.clone());
        rebuild(s, false, &neu);
        true
    }).unwrap_or(false);
    if ok { ed_preview(); }
}

fn ed_field_index(i: usize, idx: i32) {
    let ok = with_st(|s| {
        let Some(f) = ed_field_def(s, i) else { return false };
        let ed = s.ed.as_mut().unwrap();
        let mut opts = f.options.clone();
        let cur = ed.work.get(&f.key).unwrap_or("").to_string();
        if !cur.is_empty() && !opts.contains(&cur) { opts.push(cur); }
        let v = if idx <= 0 { String::new() } else { opts.get(idx as usize - 1).cloned().unwrap_or_default() };
        ed.work.set(&f.key, &v);
        ed.dirty = true;
        bank::von_hand(s, &f.key, &v);
        rebuild(s, false, &HashSet::new());
        true
    }).unwrap_or(false);
    if ok { ed_preview(); }
}

/// „↺“: den überschriebenen automatischen Wert wiederherstellen.
fn ed_field_reset(i: usize) {
    let ok = with_st(|s| {
        let Some(f) = ed_field_def(s, i) else { return false };
        let ed = s.ed.as_mut().unwrap();
        let Some(v) = ed.bm.herkunft.zurueck(&ed.work, &f.key).map(String::from) else { return false };
        ed.bm.herkunft.schreiben(&mut ed.work, &f.key, &v);
        ed.dirty = true;
        if matches!(f.key.as_str(), "Card Number" | "Issuer" | "Product") { bank::vorbelegen(s, true, Some(&f.key)); }
        true
    }).unwrap_or(false);
    if ok { ed_rebuild(true); }
}

/// Knopf an einer Editorzeile: Bankliste, Auswahlliste, Anbieter oder „QR-Code aus Bild lesen“.
fn ed_choose(i: usize) {
    enum Was { Bank(Vec<(PickRow, Option<String>)>), Liste(String, Vec<(PickRow, Option<String>)>, String, bool), Anbieter, Bild(String) }
    let Some(was) = with_st(|s| {
        let f = ed_field_def(s, i)?;
        let t = ed_type(s);
        if f.key == "Barcode Value" && crate::codekarte::ist_codekarte(&t.id) { return Some(Was::Bild(crate::codezeigen::CODE.to_string())); }
        if f.key == "SSID" || f.key == "Receive QR" || (f.key == "Barcode Value" && t.id == "frequent_flyer") || f.key == crate::totp::KEY_OTP { return Some(Was::Bild(f.key)); }
        if f.key == "Provider" && t.id == "payment_service" { return Some(Was::Anbieter); }
        if f.key == "Issuer" && t.is_payment_card { return Some(Was::Bank(bank::bankzeilen(s))); }
        let (titel, rows) = bank::feldliste(s, &t, &f)?;
        let bankliste = t.is_payment_card && f.kind != "select_free";
        Some(Was::Liste(titel, rows, f.key, bankliste))
    }).flatten() else { return };
    match was {
        Was::Bank(rows) => open_pick(&tr("chooseBank"), PickTarget::EdBank, rows, true),
        Was::Liste(titel, rows, key, bankliste) => {
            let n = rows.len();
            open_pick(&titel, PickTarget::EdValue(key, bankliste), rows, n > 12);
        }
        Was::Anbieter => pv_open(),
        Was::Bild(key) => pick_image(&key),
    }
}

/// Beschriftung des Kameraknopfs.
fn kamera_text(key: &str) -> slint::SharedString { ss(tr(key)) }

/// Bild für einen QR-Code bzw. die MRZ wählen (Android-Auswahl; die Antwort kommt über `image_picked`).
fn pick_image(key: &str) {
    ORDNERBILD.set(false);
    with_st(|s| { if let Some(ed) = s.ed.as_mut() { ed.bild_fuer = Some(key.to_string()); } });
    if !crate::bild_waehlen() {
        flash(tr("andNoImagePicker"));
    }
}

fn ed_mrz_photo() { pick_image("MRZ"); }

/// Bildauswahl abgebrochen: Das nächste Bild gehört nicht mehr hierher.
pub(crate) fn bild_abgebrochen() {
    ORDNERBILD.set(false);
    with_st(|s| { if let Some(ed) = s.ed.as_mut() { ed.bild_fuer = None; } });
}

/// Bildauswahl für andere Module (Code der Karte, Foto des Ausweises).
pub(crate) fn bild_waehlen(key: &str) { pick_image(key); }

/// Gewähltes Bild: QR-Code (WLAN bzw. Empfangs-QR) oder maschinenlesbare Zone auslesen.
pub fn image_picked(bytes: Vec<u8>, name: String) {
    if ORDNERBILD.replace(false) {
        match card::image_png(&bytes, 128) {
            Some(png) => { with_st(|s| { if let Some(fe) = s.fe.as_mut() { fe.icon = "img".into(); fe.icon_png = Some(png); } }); fe_show_icon(); }
            None => if !bytes.is_empty() { flash(tr("imageUnreadable")) },
        }
        return;
    }
    let Some(key) = with_st(|s| s.ed.as_mut().and_then(|e| e.bild_fuer.take())).flatten() else { return };
    let msg = if key == "MRZ" { mrz_from_image(&bytes, &name) }
        else if key == crate::codezeigen::CODE { crate::codezeigen::aus_bild(&bytes) }
        else if key == crate::codezeigen::FOTO { crate::codezeigen::foto_merken(bytes) }
        else if key == crate::gestalt::BILD || key == crate::gestalt::LOGO { crate::gestalt::bild_gewaehlt(&key, &bytes) }
        else if key == "page" { seitenfoto_merken(bytes) }
        else if let Some(u) = key.strip_prefix("visa:") { visumseite_anhaengen(u, bytes) }
        else { qr_from_image(&key, &bytes, &name) };
    ed_rebuild(true);
    if !msg.is_empty() { flash(msg); }
}

thread_local! {
    /// Das nächste gewählte Bild gehört zum offenen Ordner.
    static ORDNERBILD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Die nächste gewählte Datei ist ein ESTA-PDF (die Dateiauswahl teilt sich der Editor mit den Sprachdateien).
    static ESTA_WARTET: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// „ESTA aus PDF übernehmen“: Dateiauswahl des Systems; das Ergebnis kommt über `sprache::datei_geladen`.
pub(crate) fn esta_waehlen() { ESTA_WARTET.set(true); crate::sprache::laden_waehlen(); }

/// War die Dateiauswahl für ein ESTA gedacht? Dann hier übernehmen (`None` = abgebrochen, leer = nicht lesbar).
pub(crate) fn esta_datei(bytes: &Option<Vec<u8>>) -> bool {
    if !ESTA_WARTET.replace(false) { return false; }
    match bytes {
        Some(b) if b.is_empty() => flash(tr("andFileUnreadable")),
        Some(b) => esta_uebernehmen(b.clone()),
        None => {}
    }
    true
}

/// Angaben aus dem PDF eintragen und das PDF als Anhang vormerken (wie am PC).
pub(crate) fn esta_uebernehmen(bytes: Vec<u8>) {
    let r = with_st(|s| {
        let t = ed_type(s);
        let ed = s.ed.as_mut()?;
        Some(crate::esta::aus_pdf(&bytes, ed.work.get("Passport Number").unwrap_or(""), ablauf::today()).map(|a| {
            let felder = a.eintragen(&mut ed.work, &tr("estaDuration"));
            ed.pending.retain(|(n, _)| n != "ESTA.pdf");
            ed.pending.push(("ESTA.pdf".into(), bytes));
            ed.dirty = true;
            felder.iter().filter_map(|k| t.field(k)).map(field_label).collect::<Vec<_>>().join(", ")
        }))
    }).flatten();
    match r {
        Some(Ok(f)) => { ed_rebuild(true); flash(trf("estaPdfDone", &[("fields", &f)])); }
        Some(Err(f)) => flash(tr(f.schluessel())),
        None => {}
    }
}

/// Dateiendung nach dem Inhalt (die Bildauswahl liefert oft keinen Dateinamen mit Endung).
fn bild_endung(bytes: &[u8]) -> Option<&'static str> {
    match image::guess_format(bytes).ok()? { image::ImageFormat::Png => Some("png"), image::ImageFormat::Jpeg => Some("jpg"), _ => None }
}

/// „Foto der Datenseite“ im Editor: als Anhang „datenseite.<Endung>“ vormerken, gespeichert wird mit dem Eintrag.
fn seitenfoto_merken(bytes: Vec<u8>) -> String {
    let Some(ext) = bild_endung(&bytes) else { return tr("imageUnreadable") };
    let name = format!("datenseite.{ext}");
    with_st(|s| {
        let Some(ed) = s.ed.as_mut() else { return };
        ed.pending.retain(|(n, _)| !n.to_lowercase().starts_with("datenseite"));
        ed.pending.push((name.clone(), bytes));
        ed.dirty = true;
    });
    trf("photoAttached", &[("name", &name)])
}

/// Foto der Visumseite an ein Visum aus der Tabelle hängen (ersetzt ein früheres), sofort gespeichert.
fn visumseite_anhaengen(uuid: &str, bytes: Vec<u8>) -> String {
    let Some(ext) = bild_endung(&bytes) else { return tr("imageUnreadable") };
    let name = format!("datenseite.{ext}");
    let r = with_st(|s| {
        let v = s.vault.as_mut()?;
        let x = v.entries().0.into_iter().find(|e| e.uuid == uuid)?;
        let mut r = Ok(());
        for alt in x.attachments.iter().filter(|n| n.to_lowercase().starts_with("datenseite")) {
            if r.is_ok() { r = v.remove_attachment(uuid, alt); }
        }
        if r.is_ok() { r = v.add_attachment(uuid, &name, bytes); }
        Some(r)
    }).flatten();
    match r {
        Some(r) => { after_change(r, Some(trf("photoAttached", &[("name", &name)]))); String::new() }
        None => String::new(),
    }
}

/// Visa-Tabelle im Editor des Reisepasses: „add“ (Visum eintragen), „open:i“ (Visum öffnen), „photo:i“ (Foto der
/// Visumseite anhängen). Eintragen und Öffnen speichern zuerst den Pass, damit nichts verloren geht (wie am PC).
fn ed_visa(k: &str) {
    let Some((nr, folder, ids)) = with_st(|s| s.ed.as_ref().map(|ed| (ed.work.get("Document Number").unwrap_or("").trim().to_string(), ed.work.folder.clone(), ed.visa_ids.clone()))).flatten() else { return };
    if k == "add" {
        if nr.is_empty() { flash(tr("visaNeedsNumber")); return; }
        ed_save();
        if with_st(|s| s.ed.is_some()).unwrap_or(true) { return; }
        let Some(mut work) = with_st(|s| s.vault.as_mut().map(|v| v.new_entry("visa"))).flatten() else { return };
        work.set("Passport Number", &nr);
        work.folder = folder;
        open_editor(work, true);
        return;
    }
    let Some(u) = k.split_once(':').and_then(|(_, i)| i.parse::<usize>().ok()).and_then(|i| ids.get(i).cloned()) else { return };
    if k.starts_with("open:") {
        ed_save();
        if with_st(|s| s.ed.is_some()).unwrap_or(true) { return; }
        open_uuid(&u);
    } else if k.starts_with("photo:") {
        pick_image(&format!("visa:{u}"));
    }
}

fn qr_from_image(key: &str, bytes: &[u8], name: &str) -> String {
    let codes = match sonder::decode_qr_bytes(bytes) { Ok(c) => c, Err(e) => return e };
    match qr_anwenden(key, codes) {
        // Bildschirmfotos mit Zugangsdaten nicht liegen lassen.
        Ok(()) => trf("screenshotDelete", &[("file", name)]),
        Err(m) => m,
    }
}

/// Gelesene QR-Codes (Bild oder Kamera) in das Feld übernehmen; WLAN füllt SSID, Kennwort und Sicherheit.
/// Fehler: Hinweistext.
pub(crate) fn qr_anwenden(key: &str, codes: Vec<String>) -> Result<(), String> {
    with_st(|s| {
        let Some(ed) = s.ed.as_mut() else { return Err(String::new()) };
        let vorher = ed.work.values.clone();
        if key == "SSID" {
            let Some(w) = codes.iter().find_map(|c| sonder::parse_wifi_qr(c)) else { return Err(tr("wlNoQr")) };
            sonder::wifi_fill(&mut ed.work, &w);
            if ed.title.is_empty() { if let Some(win) = s.w.upgrade() { win.set_ed_entry_title(ss(&w.ssid)); } }
        } else if key == crate::totp::KEY_OTP {
            let Some(c) = codes.iter().find(|c| crate::totp::parse_uri(c).is_some() || crate::totp::einzelkonto(c).is_some()) else {
                return Err(tr(if codes.iter().any(|c| crate::totp::is_migration(c)) { "totpMigration" } else { "totpNoQr" }));
            };
            ed.work.set(key, c.trim());
            ed.totp_row = true;
        } else if key == "Barcode Value" && ed.work.type_id == "frequent_flyer" {
            // Flying-Blue-Karte: alle Felder aus dem Code; sonst nur den Code übernehmen
            if !codes.iter().any(|c| crate::vielflieger::qr_fuellen(&mut ed.work, c)) {
                let Some(c) = codes.first() else { return Err(tr("qrNone")) };
                ed.work.set("Barcode Value", c);
                ed.work.set("Barcode Format", "qr");
            }
            if ed.title.is_empty() && !ed.work.title.is_empty() {
                ed.title = ed.work.title.clone();
                if let Some(win) = s.w.upgrade() { win.set_ed_entry_title(ss(&ed.title)); }
            }
        } else {
            let Some(c) = codes.into_iter().next() else { return Err(tr("qrNone")) };
            ed.work.set(key, &c);
        }
        // Marke „aus QR“ an allen Feldern, die der Code gefüllt hat
        let neu: Vec<String> = ed.work.values.iter().filter(|(k, v)| vorher.get(*k) != Some(*v)).map(|(k, _)| k.clone()).collect();
        ed.from_mrz.retain(|k| !neu.contains(k));
        ed.from_chip.retain(|k| !neu.contains(k));
        ed.from_qr.extend(neu);
        ed.dirty = true;
        Ok(())
    }).unwrap_or(Err(String::new()))
}

/// MRZ aus einem Foto der Datenseite: erkannte Felder auf dem Übernehmen-Bildschirm zeigen (wie nach der Kamera).
fn mrz_from_image(bytes: &[u8], _name: &str) -> String {
    let Some(bild) = sonder::gray_of(bytes) else { return tr("imageUnreadable") };
    let (b, h) = bild.dimensions();
    let Some(tr_) = mrz_lesen::lies_bild(bild.as_raw(), b, h, b) else { return tr("mrzNotFound") };
    crate::einlesen::oeffnen(crate::einlesen::Quelle::Mrz, tr_.format, &tr_.zeilen, None, None, String::new());
    String::new()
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
        let Some(id) = s.ed.as_ref().and_then(|e| e.type_map.get(idx).cloned()) else { return false };
        let Some(t) = s.vault.as_ref().map(|v| typ(v, &id)) else { return false };
        let Some(ed) = s.ed.as_mut() else { return false };
        if t.id == ed.work.type_id { return false; }
        ed.work.type_id = t.id.clone();
        for f in &t.fields {
            if let Some(dv) = f.default_value.as_deref().filter(|d| !d.is_empty()) {
                // Vorgaben, die von Cardfold stammen, folgen dem neuen Typ.
                if ed.work.get(&f.key).is_none() || ed.bm.herkunft.ist_eigen(&ed.work, &f.key) { ed.bm.herkunft.schreiben(&mut ed.work, &f.key, dv); }
            }
        }
        ed.dirty = true;
        bank::vorbelegen(s, true, None);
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

pub fn ed_set_design(d: CardDesign) {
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
    // Wechsel auf ein allgemeines Muster: das Banklogo der bisherigen Karte mitnehmen. Eigenes Bild und Ausrichtung
    // des bisherigen Designs gehen mit der Vorlage verloren – wie am PC.
    let Some(d) = with_st(|s| s.ed.as_ref().and_then(|_| s.tpl.design_by_id(id).cloned().map(|d| crate::entwurf::mit_banklogo(d, &ed_design(s))))).flatten() else { return };
    ed_set_design(d);
}

/// Der Eintrag hat einen neu angelegten Kartentyp bekommen („Als eigenen Kartentyp speichern“).
pub fn typ_uebernommen() { ed_rebuild(true); ed_templates(); }

/// Auswahlmenü für die Schlüsseldatei (Beschriftung, Kennung)
pub fn schluessel_menue(titel: String, zeilen: Vec<(String, String)>) {
    let rows = zeilen.into_iter().map(|(t, id)| (PickRow { title: ss(t), sub: ss(""), head: ss(""), on: false }, Some(id))).collect();
    open_pick(&titel, PickTarget::Schluessel, rows, false);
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
        w.set_af_options(ss(""));
        w.set_af_select_from(CUSTOM_SELECT_FROM as i32);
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
        let options = if matches!(kind, "select" | "select_free") { types::parse_options(&w.get_af_options()) } else { vec![] };
        // Eine Auswahlliste ohne Einträge hätte nichts zum Wählen.
        if kind == "select" && options.is_empty() { w.set_af_error(ss(tr("optionsRequired"))); return false; }
        let mut f = FieldDef::custom(&name, kind);
        f.options = options;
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
        if f.key == crate::totp::KEY_OTP { ed.totp_row = false; }
        ed.dirty = true;
        true
    }).unwrap_or(false);
    if ok { ed_rebuild(true); }
}

/// „Zwei-Faktor-Code einrichten“: leere Zeile für das Geheimnis (eintippen, Adresse einfügen, QR-Code per Kamera oder Bild).
fn ed_totp_add() {
    with_st(|s| { if let Some(ed) = s.ed.as_mut() { ed.totp_row = true; } });
    ed_rebuild(true);
}

/// „Weitere Adresse“: leere Zeile für eine zweite Webadresse desselben Kontos.
fn ed_address_add() {
    with_st(|s| { if let Some(ed) = s.ed.as_mut() { ed.work.values.insert(adressen::freies_feld(|k| ed.work.values.contains_key(k)), String::new()); } });
    ed_rebuild(true);
}

// ---- Passwortgenerator -------------------------------------------------------------------------

fn ed_generate(i: usize) {
    with_st(|s| { if let Some(ed) = s.ed.as_mut() { ed.gen_target = Some(i); } s.w().set_gen_open(true); });
    gen_refresh();
}

fn gen_refresh() {
    with_st(|s| {
        let w = s.w();
        let key = |lvl: usize| ["strength_veryWeak", "strength_weak", "strength_fair", "strength_strong", "strength_veryStrong"][lvl.min(4)];
        if w.get_gen_words() {
            // Passphrase aus der eingebauten Wortliste zur Sprache; Stärke aus der Entropie des Verfahrens.
            let code = crate::i18n::code(crate::sprache::aktuell());
            let liste = crate::passphrase::wortliste(&code);
            let o = crate::passphrase::Optionen { woerter: w.get_gen_word_count().round().max(1.0) as usize, trenner: w.get_gen_separator().to_string(),
                                                  gross: w.get_gen_capitalize(), ziffer: w.get_gen_digit() };
            let pw = crate::passphrase::erzeugen(liste, &o);
            let bits = crate::passphrase::entropie_bits(liste.len(), o.woerter, o.ziffer);
            let lvl = crate::passphrase::stufe(bits);
            w.set_gen_strength(ss(format!("{} ({} bit) · {}", trf("strength", &[("level", &tr(key(lvl)))]), bits.round(),
                trf("generatorListInfo", &[("count", &liste.len().to_string()), ("bits", &crate::passphrase::bits_text(liste.len(), &code))]))));
            w.set_gen_level(lvl as i32);
            w.set_gen_value(ss(pw));
            return;
        }
        let pw = pwgen::generate(w.get_gen_length().round().max(8.0) as usize, w.get_gen_lower(), w.get_gen_upper(), w.get_gen_digits(), w.get_gen_symbols(), w.get_gen_ambiguous()).unwrap_or_default();
        let lvl = pwgen::strength(&pw);
        let key = key(lvl);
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

/// Eigene Felder des Eintrags, wie sie im Tresor stehen; leer = keine.
pub(crate) fn eigene_felder(ed: &Ed) -> String {
    if ed.custom.is_empty() { String::new() } else { serde_json::Value::Array(ed.custom.iter().map(FieldDef::to_json).collect()).to_string() }
}

fn ed_save() {
    enum Out { Err(String), Saved { uuid: String, learned: Option<String> } }
    let out = with_st(|s| {
        if s.ed.is_none() || s.vault.is_none() { return None; }
        let t = ed_type(s);
        let auto = auto_title(s);
        let daten = bank::daten(s);
        let land = bank::land(s);
        let w = s.w();
        let ed = s.ed.as_mut().unwrap();
        // Vielfliegerkonto: Anmeldeseite des Programms als Webadresse, solange keine eingetragen ist
        if t.id == "frequent_flyer" && ed.work.get("URL").is_none() {
            if let Some(u) = ed.work.get("Program").and_then(crate::vielflieger::login_url) { ed.work.set("URL", &u); }
        }
        for f in t.fields.iter().chain(ed.custom.iter()) {
            if f.kind == "expiry" {
                if let Some(v) = ed.work.get(&f.key).map(String::from) {
                    match templates::normalize_expiry(&v) { Some(n) => ed.work.set(&f.key, &n), None => return Some(Out::Err(format!("{}: {}", field_label(f), t_or("invalidExpiry", "MM/JJ")))) }
                }
            }
            // Lücken gehören zur Anzeige, nicht in den gespeicherten Wert (auch bei übernommenen Einträgen)
            if matches!(f.kind.as_str(), "pan" | "iban" | "bic") {
                if let Some(n) = ed.work.get(&f.key).map(|v| crate::klickfeld::reiner_wert(&f.kind, &f.key, v)) { ed.work.set(&f.key, &n); }
            }
            // Datum einheitlich TT.MM.JJJJ (12081984 → 12.08.1984)
            if f.kind == "date" {
                if let Some(n) = ed.work.get(&f.key).and_then(|v| ablauf::normalize_date(v, &f.key)) { ed.work.set(&f.key, &n); }
            }
        }
        crate::esta::ergaenzen(&mut ed.work, &tr("estaDuration"));
        ed.work.values.retain(|k, v| !adressen::ist_weitere(k) || !v.trim().is_empty());
        let extra = eigene_felder(ed);
        ed.work.set(EXTRA_FIELDS_KEY, &extra);
        let title = w.get_ed_entry_title().trim().to_string();
        ed.work.title = if title.is_empty() { auto } else { title };
        // Neu eingetipptes Zwei-Faktor-Geheimnis als otpauth://-Adresse ablegen (wie KeePassXC); Adressen bleiben.
        if let Some(raw) = ed.work.get(crate::totp::KEY_OTP).map(String::from) {
            let user = ed.work.get("UserName").unwrap_or("").to_string();
            match crate::totp::for_save(&raw, &ed.work.title, &user) {
                Ok(Some(v)) => ed.work.set(crate::totp::KEY_OTP, &v),
                Ok(None) => {}
                Err(()) => return Some(Out::Err(tr("totpInvalid"))),
            }
        }
        ed.work.modified = chrono::Utc::now().naive_utc();
        let (basis, work) = (ed.basis.clone(), ed.work.clone());
        let (bank, manual) = (ed.bank.clone(), ed.bank_manual);
        // Vorgemerkte Anhänge (Lichtbild aus dem Chip, Foto der Datenseite) verschlüsselt im Eintrag ablegen;
        // ein neues Foto der Datenseite ersetzt das bisherige. Kopien: Scheitert das Speichern, bleibt alles im Editor.
        let (pending, removed) = (ed.pending.clone(), ed.removed.clone());
        let v = s.vault.as_mut().unwrap();
        if let Err(e) = v.speichern_ab(&basis, &work) { return Some(Out::Err(trf("saveFailed", &[("error", &e.to_string())]))); }
        // Der Eintrag steht jetzt im Tresor. Scheitert danach ein Anhang, gilt beim nächsten „Speichern“ dieser Stand als Ausgangsfassung.
        let ed = s.ed.as_mut().unwrap();
        (ed.is_new, ed.basis) = (false, work.clone());
        // Ebenso ersetzt ein neues Foto des Mitgliedsausweises („foto…“) das bisherige.
        for prefix in ["datenseite", "foto"] {
            if pending.iter().any(|(n, _)| n.to_lowercase().starts_with(prefix)) {
                for alt in work.attachments.iter().filter(|n| n.to_lowercase().starts_with(prefix) && !pending.iter().any(|(p, _)| p == *n)) {
                    if let Err(e) = v.remove_attachment(&work.uuid, alt) { return Some(Out::Err(trf("saveFailed", &[("error", &e.to_string())]))); }
                }
            }
        }
        for n in removed.iter().filter(|n| !pending.iter().any(|(p, _)| p == *n)) {
            if let Err(e) = v.remove_attachment(&work.uuid, n) { return Some(Out::Err(trf("saveFailed", &[("error", &e.to_string())]))); }
        }
        for (n, b) in pending {
            if let Err(e) = v.add_attachment(&work.uuid, &n, b) { return Some(Out::Err(trf("saveFailed", &[("error", &e.to_string())]))); }
        }
        let pan = templates::digits(work.get("Card Number").unwrap_or(""));
        let mut learned = None;
        // Gemerkt wird nur, was die Liste nicht schon selbst erkennt (wie am PC).
        if let (true, Some(b)) = (manual, bank) {
            if pan.len() >= 6 {
                let prefix = pan[..6].to_string();
                let schon = daten.aus_nummer(&pan, &HashMap::new()).and_then(|t| t.bank.map(|x| daten.im_land(x, land.as_deref()).id.clone())) == Some(b.clone());
                if !schon && v.learned_bins().get(&prefix) != Some(&b) && v.learn_bin(&prefix, &b).is_ok() {
                    let name = daten.bank(&b).map(|x| x.kurz().to_string()).unwrap_or(b.clone());
                    learned = Some(trf("bankLearned", &[("prefix", &prefix), ("bank", &name)]));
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
            after_change(Ok(()), Some(learned.unwrap_or_else(|| tr("saved"))));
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
    crate::entwurf_handy::erledigt();
    with_st(|s| {
        s.ed = None;
        s.ed_gen += 1;
        s.tpl_model.set_vec(vec![]);
        let w = s.w();
        w.set_ed_fields(model(vec![]));
        w.set_ed_preview(Image::default());
        w.set_ed_mrz(Image::default());
        w.set_ed_mrz_show(false);
        w.set_ed_entry_title(ss(""));
        w.set_gen_open(false);
        w.set_af_open(false);
    });
}


// ---- Einstellungen: Tresorname, Hauptpasswort --------------------------------------------------

fn st_rename(name: &str) {
    let name = name.trim().to_string();
    if name.is_empty() { flash(tr("andNameRequired")); return; }
    let r = with_st(|s| s.vault.as_mut().map(|v| v.rename(&name))).flatten().unwrap_or(Ok(()));
    let ok = r.is_ok();
    after_change(r, Some(trf("andVaultRenamed", &[("name", &name)])));
    if ok { with_st(|s| { s.show_cfg(); s.w().set_screen(ss("settings")); }); }
}

fn open_pwchange() {
    with_st(|s| { let w = s.w(); w.set_pc_reset(false); w.set_pc_a(ss("")); w.set_pc_error(ss("")); w.set_pc_busy(false); w.set_screen(ss("pwchange")); });
}

fn pc_submit(a: &str, b: &str, c: &str) {
    let Some(w) = with_st(|s| s.w()) else { return };
    // Nach „Vergessen“ in der Passwort-Erinnerung: neues Passwort ohne das alte (der Tresor ist ja offen).
    let reset = w.get_pc_reset();
    let ok_old = reset || with_st(|s| s.vault.as_ref().is_some_and(|v| v.verify_password(a))).unwrap_or(false);
    if !ok_old { w.set_pc_error(ss(tr("wrongPassword"))); return; }
    if b.chars().count() < MIN_PW { w.set_pc_error(ss(trf("passwordTooShort", &[("min", &MIN_PW.to_string())]))); return; }
    if b != c { w.set_pc_error(ss(tr("passwordsDoNotMatch"))); return; }
    let bio = with_st(|s| s.vault.as_ref().map(|v| v.path.clone())).flatten().filter(|p| bio::da(p));
    let r = with_st(|s| s.vault.as_mut().map(|v| v.change_password(b))).flatten().unwrap_or(Ok(()));
    match r {
        Err(e) => w.set_pc_error(ss(trf("saveFailed", &[("error", &e.to_string())]))),
        Ok(()) => {
            with_st(|s| s.password_frueher = Some(std::mem::replace(&mut s.password, b.to_string())));
            crate::merke(crate::reminder_reset);
            w.set_pc_a(ss(""));
            w.set_pc_reset(false);
            w.set_screen(ss(if reset { "list" } else { "settings" }));
            sync_android::push(true);
            crate::apple_ablage();
            if let Some(p) = bio {
                // Hinter dem Fingerabdruck liegt noch das alte Passwort: verwerfen und mit dem neuen einrichten.
                bio::weg(&p);
                w.set_bio_enrolled(false);
                flash(tr("andPwChangedBio"));
                bio::merken(&p, b);
            } else {
                flash(tr("passwordChanged"));
            }
            gespeichert_melden();
        }
    }
}

// ---- Verbinden ---------------------------------------------------------------------------------

pub fn connect(w: &AppWindow) {
    w.on_new_entry(new_entry);
    w.on_new_folder(new_folder);
    w.on_folder_edit(folder_edit);
    w.on_open_trash(open_trash);
    w.on_d_favorite_toggle(d_favorite);
    w.on_d_edit(d_edit);
    w.on_d_move(d_move);
    w.on_d_trash(d_trash);
    w.on_d_archive(d_archive);
    w.on_nt_pick(|i| nt_pick(i as usize));
    w.on_ed_type_changed(|i| ed_type_changed(i.max(0) as usize));
    w.on_ed_folder_changed(|i| ed_folder_changed(i.max(0) as usize));
    w.on_ed_field_edited(|i, t| ed_field_edited(i as usize, t.to_string()));
    w.on_ed_field_left(|i| ed_field_left(i as usize));
    w.on_ed_field_index(|i, k| ed_field_index(i as usize, k));
    w.on_ed_field_reveal(|i| ed_reveal(i as usize));
    w.on_ed_field_generate(|i| ed_generate(i as usize));
    w.on_ed_field_remove(|i| ed_remove_field(i as usize));
    w.on_ed_field_reset(|i| ed_field_reset(i as usize));
    w.on_ed_field_choose(|i| ed_choose(i as usize));
    w.on_ed_mrz_photo(ed_mrz_photo);
    w.on_ed_page_photo_pick(|| pick_image("page"));
    w.on_ed_esta_pdf(esta_waehlen);
    w.on_ed_visa(|k| ed_visa(&k));
    w.on_ed_field_scan(|i| {
        if let Some(key) = with_st(|s| ed_field_def(s, i.max(0) as usize).map(|f| f.key)).flatten() { crate::einlesen::feld_scannen(key); }
    });
    crate::einlesen::connect(w);
    w.on_ed_add_field(ed_add_field);
    w.on_ed_totp_add(ed_totp_add);
    w.on_ed_address_add(ed_address_add);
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
    w.on_fe_bild(fe_bild);
    w.on_fe_save(fe_save);
    w.on_fe_dissolve(fe_dissolve);
    w.on_st_rename(|n| st_rename(&n));
    w.on_open_pwchange(open_pwchange);
    w.on_pc_submit(|a, b, c| pc_submit(&a, &b, &c));
}

#[cfg(test)]
mod reihenfolge_tests {
    use super::*;

    fn keys(rows: &[EdRow]) -> Vec<String> {
        rows.iter().filter_map(|r| match r { EdRow::Field(f, _) => Some(f.key.clone()), EdRow::Title => Some(String::new()), _ => None }).collect()
    }

    /// 5.10: Bearbeiten folgt dem Kartentyp, auch bei der Bankkarte; die Bezeichnung steht hinter dem Produkt (wie am PC).
    #[test]
    fn editor_folgt_dem_kartentyp() {
        let t = types::builtin_type("credit_card").unwrap();
        let k = keys(&ed_rows_of_type(t, &|_| true));
        let mut soll: Vec<String> = t.fields.iter().map(|f| f.key.clone()).collect();
        let p = soll.iter().position(|k| k == "Product").unwrap();
        soll.insert(p + 1, String::new());
        assert_eq!(k, soll);
        assert_eq!(k[..8], ["Card Number", "Issuer", "Product", "", "Card Kind", "Network", "Network 2", "Cardholder"]);
        // Geänderte Reihenfolge im Kartentyp gilt auch im Editor
        let mut t2 = t.clone();
        let n = t2.fields.iter().position(|f| f.key == "Network").unwrap();
        let f = t2.fields.remove(n);
        t2.fields.insert(0, f);
        assert_eq!(keys(&ed_rows_of_type(&t2, &|_| true))[..5], ["Network", "Card Number", "Issuer", "Product", ""]);
        // Andere Typen: Bezeichnung vorn
        let w = types::builtin_type("wifi").unwrap();
        assert_eq!(keys(&ed_rows_of_type(w, &|_| true))[0], "");
    }

    /// 7.10: Auswahllisten als eigene Felder, Einträge aus Text.
    #[test]
    fn eigene_auswahllisten() {
        assert_eq!(&CUSTOM_KINDS[CUSTOM_SELECT_FROM..], ["select", "select_free"]);
        assert_eq!(types::parse_options("Gold, Silber;gold\nBronze"), ["Gold", "Silber", "Bronze"]);
    }
}
