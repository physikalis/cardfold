//! Cardfold im Browser – nur lesen. Der Tresor wird ausschließlich im Speicher dieses Tabs
//! entschlüsselt; es gibt keinen Netzwerkcode und kein Speichern.
//! Anzeige wie am PC (src/main.rs) und auf dem Handy (android/rust/src/lib.rs, sonder.rs, ablauf.rs):
//! Sonderkarten über `doks`/`vorlagen`, Kategorien, Ablaufmarken, MRZ, eingetragene Visa.

#[path = "../../src/design.rs"] #[allow(dead_code)] mod design;
#[path = "../../src/card.rs"] #[allow(dead_code)] mod card;
#[path = "../../src/klickfeld.rs"] mod klickfeld;
#[path = "../../src/strichcode.rs"] #[allow(dead_code)] mod strichcode;
// Kunden- und Mitgliedskarten mit QR- bzw. Strichcode (wie am PC und am Handy)
#[path = "../../src/codekarte.rs"] #[allow(dead_code)] mod codekarte;
#[path = "../../src/templates.rs"] #[allow(dead_code)] mod templates;
#[path = "../../src/types.rs"] #[allow(dead_code)] mod types;
#[path = "../../src/vault.rs"] #[allow(dead_code)] mod vault;
#[path = "../../src/i18n.rs"] #[allow(dead_code)] mod i18n;
#[path = "../../src/icons.rs"] #[allow(dead_code)] mod icons;
#[path = "../../src/doks.rs"] #[allow(dead_code)] mod doks;
#[path = "../../src/vorlagen.rs"] #[allow(dead_code)] mod vorlagen;
// Vielfliegerkonten: Kartenbild, Stufen und Vorteile (wie am PC und auf dem Handy)
#[path = "../../src/vielflieger.rs"] #[allow(dead_code)] mod vielflieger;
// Zwei-Faktor-Codes (RFC 6238) aus KeePassXC- und KeePass-2-Feldern, wie am PC und auf dem Handy
#[path = "../../src/totp.rs"] #[allow(dead_code)] mod totp;
// ESTA-Regeln zum Eintrag (ohne die Übernahme aus dem PDF)
#[path = "../../src/esta.rs"] #[allow(dead_code)] mod esta;
// KeePass-Feldverweise, Platzhalter und Passkeys lesen (wie am PC)
#[path = "../../src/verweise.rs"] #[allow(dead_code)] mod verweise;
#[path = "sync_stub.rs"] mod sync;
// Konto-Karte mit GiroCode, Visa-Tabelle, Foto der Datenseite, Feldnummern (gemeinsam mit dem Handy)
#[path = "../../android/rust/src/gemeinsam.rs"] #[allow(dead_code)] mod gemeinsam;
mod datenort;
mod ablauf;
mod sprachen;

mod logos { include!(concat!(env!("OUT_DIR"), "/logos.rs")); }

use base64::Engine as _;
use chrono::TimeZone as _;
use design::CardDesign;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use types::{CardType, FieldDef, INTERNAL_KEYS};
use vault::{Entry, Folder, Vault, VaultError};
use wasm_bindgen::prelude::*;

struct Open { v: Vault, live: Vec<Entry>, types: Vec<CardType>, folders: Vec<Folder>, archive: HashSet<String>, lang: usize }

thread_local! {
    static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
    static TPL: templates::Templates = templates::Templates::load();
}

fn b64(b: &[u8]) -> String { base64::engine::general_purpose::STANDARD.encode(b) }

fn logo_uri(name: &str) -> Option<String> {
    logos::LOGOS.iter().find(|(n, _)| *n == name).map(|(_, b)| format!("data:image/svg+xml;base64,{}", b64(b)))
}

fn mime_of(name: &str) -> &'static str {
    let l = name.to_lowercase();
    if l.ends_with(".png") { "image/png" } else if l.ends_with(".jpg") || l.ends_with(".jpeg") { "image/jpeg" }
    else if l.ends_with(".webp") { "image/webp" } else if l.ends_with(".gif") { "image/gif" } else if l.ends_with(".svg") { "image/svg+xml" } else { "application/octet-stream" }
}

fn data_uri(name: &str, bytes: &[u8]) -> String { format!("data:{};base64,{}", mime_of(name), b64(bytes)) }

fn t(key: &str, lang: usize) -> String { i18n::tr(key, lang) }
fn tf(key: &str, lang: usize, a: &[(&str, &str)]) -> String { i18n::trf(key, lang, a) }
fn t_or(k: &str, fallback: &str, lang: usize) -> String { if i18n::has(k) { t(k, lang) } else { fallback.to_string() } }

fn field_label(f: &FieldDef, lang: usize) -> String {
    if let Some(k) = f.label_key.as_deref().filter(|k| i18n::has(k)) { return t(k, lang); }
    if let Some(c) = f.custom_label.as_deref().filter(|c| !c.trim().is_empty()) {
        // Felder ohne Definition (z. B. aus KeePassXC) tragen ihren Schlüssel als Namen
        let k = match c { "UserName" => "field_userName", "Password" => "field_password", "URL" => "field_url", "Notes" => "field_notes", _ => "" };
        return if k.is_empty() { c.to_string() } else { t(k, lang) };
    }
    f.key.clone()
}

fn type_name(ty: &CardType, lang: usize) -> String {
    if let Some(k) = ty.name_key.as_deref().filter(|k| i18n::has(k)) { return t(k, lang); }
    if let Some(c) = ty.custom_name.as_deref().filter(|c| !c.trim().is_empty()) { return c.to_string(); }
    ty.id.clone()
}

/// Auswahlwerte übersetzt (wie `option_label` am Handy).
fn option_label(f: &FieldDef, v: &str, lang: usize) -> String {
    let t_or = |k: String| if i18n::has(&k) { t(&k, lang) } else { v.to_string() };
    match f.key.as_str() {
        "Network" | "Network 2" => t_or(format!("network_{v}")),
        "Card Kind" => t_or(format!("cardKind_{v}")),
        "Document Type" => t_or(format!("docType_{v}")),
        "Account Type" => t_or(format!("accountType_{v}")),
        "WiFi Security" => if v == "none" { t("wifiSecurity_none", lang) } else { v.to_uppercase() },
        "Barcode Format" => match v {
            "none" => t("barcode_none", lang),
            _ => { let n = strichcode::format_name(v); if n.is_empty() { v.into() } else { n.into() } }
        },
        "Code Design" => t_or(format!("codeDesign_{v}")),
        "Brand Color" => t_or(format!("brandColor_{v}")),
        "Provider" => doks::provider(v).map(|p| p.1.to_string()).unwrap_or_else(|| t_or(format!("provider_{v}"))),
        "Sex" => t_or(format!("sex_{v}")),
        "Entries" => t_or(format!("entries_{v}")),
        "Billing Cycle" => t_or(format!("billing_{v}")),
        "Notice Period" => t_or(format!("notice_{v}")),
        _ => v.to_string(),
    }
}

/// Anzeige wie am PC: Auswahlwerte übersetzt, Nummer gruppiert, Ja/Nein, Datum TT.MM.JJJJ.
fn display(f: &FieldDef, v: &str, lang: usize) -> String {
    if f.key == "Program" { return vielflieger::programm(v).map(|p| p.name.clone()).unwrap_or_else(|| if v == "other" { t("program_other", lang) } else { v.to_string() }); }
    match f.kind.as_str() {
        "pan" => card::format_pan(v),
        "iban" => card::group4(v),
        "boolean" => t(if v == "true" { "yes" } else { "no" }, lang),
        "select" | "select_free" => option_label(f, v, lang),
        // Ältere Einträge: Datum einheitlich TT.MM.JJJJ zeigen (gespeichert bleibt, was da steht)
        "date" => ablauf::normalize_date(v, &f.key).unwrap_or_else(|| v.to_string()),
        _ => v.to_string(),
    }
}

fn type_of(o: &Open, id: &str) -> CardType { o.types.iter().find(|t| t.id == id).cloned().unwrap_or_else(|| gemeinsam::als_karte(&o.v, o.v.type_by_id(id))) }

fn design_for(e: &Entry, ty: &CardType) -> CardDesign {
    if let Some(d) = &e.design { return d.clone(); }
    TPL.with(|tpl| ty.default_design_id.as_deref().and_then(|id| tpl.design_by_id(id)).cloned()).unwrap_or_else(CardDesign::fallback)
}

fn face_of(e: &Entry, ty: &CardType, masked: bool) -> card::Face {
    let plain = |k: &str| e.get(k).map(str::trim).filter(|v| !v.is_empty()).map(String::from);
    let on_card = |k: &str| plain(k).filter(|_| ty.field(k).is_none_or(|f| f.show_on_card));
    card::Face { issuer: plain("Issuer"), product: plain("Product"), number: on_card("Card Number"), holder: on_card("Cardholder"),
                 expiry: on_card("Expiry"), valid_from: on_card("Valid From"), cvv: on_card("CVV"), network: plain("Network"), masked,
                 iban: on_card("IBAN"), phone: plain("Service Phone"),
               sperre: plain("Block Hotline Domestic"), sperre_ausland: plain("Block Hotline International"), web: plain("URL"),
                 barcode: plain("Barcode Value").map(|v| (e.get("Barcode Format").unwrap_or("code128").to_string(), v))
                     .filter(|(f, _)| strichcode::FORMATE_1D.contains(&f.as_str())) }
}

/// Diskrete Kachel: Inhaber und Daten verdecken (wie `mask_face` am PC, Ziffern als Punkte).
fn mask_face(f: &mut card::Face) {
    let dots = |s: &str| s.chars().map(|c| if c.is_alphanumeric() { '•' } else { c }).collect::<String>();
    if let Some(h) = f.holder.as_mut() { *h = dots(h); }
    let date = |s: &str| s.chars().map(|c| if c.is_ascii_digit() { '•' } else { c }).collect::<String>();
    if let Some(x) = f.expiry.as_mut() { *x = date(x); }
    if let Some(x) = f.valid_from.as_mut() { *x = date(x); }
    if let Some(x) = f.iban.as_mut() {
        let keep: String = x.chars().rev().filter(|c| c.is_ascii_alphanumeric()).take(4).collect::<Vec<_>>().into_iter().rev().collect();
        *x = format!("•••• •••• •••• {keep}");
    }
}

fn logos_for(d: &CardDesign, network: Option<&str>) -> card::Logos {
    card::logos_with(d, network, logo_uri)
}

fn bank_logo(bank: &str) -> Option<String> {
    TPL.with(|tpl| tpl.bank(bank).and_then(|b| b.products.iter().find_map(|p| logos_for(&p.design, None).bank)))
}

/// Felder des Typs, eigene Zusatzfelder und übrige Werte ohne Definition (wie `all_fields` am PC).
fn all_fields(e: &Entry, t: &CardType) -> Vec<FieldDef> {
    let mut out = t.fields.clone();
    let mut known: HashSet<String> = t.fields.iter().map(|f| f.key.clone()).collect();
    for f in types::parse_extra_fields(e.values.get(types::EXTRA_FIELDS_KEY).map(String::as_str)) { if known.insert(f.key.clone()) { out.push(f); } }
    // Passkey-Felder (KPEX_PASSKEY_*) nie als Zusatzfeld; geschützt gespeicherte fremde Felder verdeckt.
    let mut rest: Vec<&String> = e.values.keys()
        .filter(|k| !INTERNAL_KEYS.contains(&k.as_str()) && !known.contains(*k) && !k.starts_with("cardfold.") && *k != "Title" && !types::hidden_field(k)).collect();
    rest.sort();
    for k in rest {
        // Bekannte Felder (auch frühere Bankkartenfelder) mit Bezeichnung und Schutz
        let mut f = types::orphan_field_of(k, e.protected.contains(k));
        if f.custom_label.is_some() && k == "Notes" { f.kind = "multiline".into(); }
        let l = k.to_lowercase();
        f.protected |= k == "Password" || l.contains("pin") || l.contains("cvv");
        out.push(f);
    }
    out
}

/// Pfad eines Ordners („Bank › Visa“).
fn folder_path(folders: &[Folder], uuid: &str) -> String {
    let mut parts = vec![];
    let mut cur = uuid.to_string();
    for _ in 0..32 {
        if cur.is_empty() { break; }
        match folders.iter().find(|f| f.uuid == cur) { Some(f) => { parts.push(f.name.clone()); cur = f.parent.clone(); } None => break }
    }
    parts.reverse();
    parts.join(" › ")
}

/// Sonderkarten zeichnet doks.rs, die Konto-Karte mit GiroCode `gemeinsam.rs` (None = normale Karte aus card.rs).
/// `masked` = diskrete Kachel.
fn special_svg(o: &Open, e: &Entry, ty: &CardType, back: bool, masked: bool) -> Option<String> {
    if !gemeinsam::sonderkarte(&ty.id) { return None; }
    let lang = o.lang;
    // Daten auf der Karte wie in den Details als TT.MM.JJJJ (gespeichert bleibt, was da steht)
    let get = |k: &str| e.get(k).map(|v| match ty.field(k) {
        Some(f) if f.kind == "date" => ablauf::normalize_date(v, k).unwrap_or_else(|| v.to_string()),
        _ => v.to_string(),
    });
    let vals = doks::Values { get: &get };
    let labels = |k: &str| ty.field(k).map(|f| field_label(f, lang)).unwrap_or_else(|| t_or(k, k, lang));
    let att = |n: &str| o.v.attachment(&e.uuid, n).map(|b| data_uri(n, &b));
    let look = || {
        let (base, text) = match (e.design.as_ref(), ty.id.as_str()) {
            (Some(d), _) => (d.base.colors.clone(), d.text_color),
            (None, "wifi") => (vec![0xFF0F5E63, 0xFF0A3F43], 0xFFFFFFFF),
            (None, "payment_service") => (vec![], 0xFFFFFFFF),
            _ => (vec![0xFF37474F, 0xFF263238], 0xFFFFFFFF),
        };
        let own = e.design.as_ref().and_then(|d| d.bank_logo_ref.as_deref()).and_then(|r| r.strip_prefix("attachment:")).and_then(att);
        let logo = own.or_else(|| e.design.as_ref().and_then(|d| logos_for(d, None).bank));
        doks::Look { base, text, logo }
    };
    let photo = || -> Option<String> {
        let is_img = |n: &str| { let l = n.to_lowercase(); (l.starts_with("foto") || l.starts_with("photo") || l.starts_with("bild")) && (l.ends_with(".jpg") || l.ends_with(".jpeg") || l.ends_with(".png")) };
        att(e.attachments.iter().find(|n| is_img(n))?)
    };
    if ty.id == "bank_account" { return Some(gemeinsam::giro_svg(e, &look(), back, masked, lang)); }
    if codekarte::ist_codekarte(&ty.id) {
        let daten = codekarte::daten(e, ty, &look(), photo(), &labels);
        return Some(doks::special_svg(&doks::Special::Code { daten }, &vals, &labels, back, masked));
    }
    let photo_s;
    let special = match ty.id.as_str() {
        "wifi" => doks::Special::Wifi { look: look() },
        "payment_service" => doks::Special::Payment { look: look(), logo: doks::payment_logo(true, &get, &logo_uri) },
        "frequent_flyer" => {
            let name = if e.title.trim().is_empty() { type_name(ty, lang) } else { e.title.clone() };
            doks::Special::Flyer { flyer: vielflieger::karte(&get, &name, &|n: &[String]| n.iter().find_map(|x| logo_uri(x))) }
        }
        "general_card" => {
            let (off, cols) = types::general_layout(e.get(types::F_LAYOUT));
            let rows = all_fields(e, ty).into_iter()
                .filter(|f| !INTERNAL_KEYS.contains(&f.key.as_str()) && !matches!(f.key.as_str(), "Notes" | "Barcode Value" | "Barcode Format") && !off.contains(&f.key))
                .filter_map(|f| { let val = e.get(&f.key)?.trim().to_string(); (!val.is_empty()).then(|| (field_label(&f, lang), if f.protected { "••••••".into() } else { val })) })
                .collect();
            let title = if e.title.trim().is_empty() { type_name(ty, lang) } else { e.title.clone() };
            let code = e.get("Barcode Value").map(|x| (e.get("Barcode Format").unwrap_or("").to_string(), x.to_string())).filter(|(f, _)| f != "none");
            doks::Special::General { title, rows, code, look: look(), cols }
        }
        _ => {
            let kind = doks::doc_kind(&ty.id, e.get("Document Type"))?;
            photo_s = photo();
            doks::Special::Doc { kind, photo: photo_s.as_deref() }
        }
    };
    Some(doks::special_svg(&special, &vals, &labels, back, masked))
}

/// Welcher QR-Code zu einem Eintrag gehört (Titel, Inhalt); nie für Passwörter (wie `qr_of` am PC).
fn qr_of(e: &Entry, ty: &CardType, lang: usize) -> Option<(String, String)> {
    let g = |k: &str| e.get(k).unwrap_or("").trim().to_string();
    match ty.id.as_str() {
        "wifi" if !g("SSID").is_empty() => Some((t("qrWifi", lang), doks::wifi_qr(&g("SSID"), &g("Password"), &g("WiFi Security"), g("Hidden Network") == "true"))),
        "payment_service" if !g("Receive QR").is_empty() => Some((t("qrReceive", lang), g("Receive QR"))),
        "general_card" | "membership" | "customer_card" | "frequent_flyer" if !g("Barcode Value").is_empty() && matches!(g("Barcode Format").as_str(), "" | "qr") => Some((t("qrCode", lang), g("Barcode Value"))),
        _ => None,
    }
}

/// MRZ eines Ausweises/Passes aus seinen Feldern (leer bei anderen Typen, beim Führerschein und ohne Nummer).
fn mrz_of(e: &Entry, ty: &CardType) -> Vec<String> {
    let Some(kind) = doks::doc_kind(&ty.id, e.get("Document Type")) else { return vec![] };
    if e.get("Document Number").is_none() { return vec![]; }
    let get = |k: &str| e.get(k).map(String::from);
    doks::mrz_lines(kind, &doks::Values { get: &get })
}

/// Webseite eines Bezahldienstes zum Öffnen (wie src/share.rs).
fn provider_web(id: &str) -> Option<&'static str> {
    Some(match id {
        "yape" => "https://www.yape.com.pe", "plin" => "https://www.plin.pe", "paypal" => "https://www.paypal.com", "wise" => "https://wise.com",
        "revolut" => "https://www.revolut.com", "bizum" => "https://bizum.es", "mbway" => "https://www.mbway.pt", "twint" => "https://www.twint.ch",
        "swish" => "https://www.swish.nu", "vipps" => "https://vippsmobilepay.com", "mercadopago" => "https://www.mercadopago.com",
        "nequi" => "https://www.nequi.com.co", "daviplata" => "https://www.daviplata.com", "zelle" => "https://www.zellepay.com",
        "venmo" => "https://venmo.com", "cashapp" => "https://cash.app", "alipay" => "https://www.alipay.com",
        _ => return None,
    })
}

/// Fehler beim Öffnen: „wrong-password“ als Kennung (die Oberfläche zeigt `wrongPasswordOrKeyfile`), sonst die Einzelheit.
/// Meldungen der KeePass-Bibliothek sind englische Fachtexte; den deutschen Vorsatz „Schlüsseldatei: “ aus
/// vault.rs übersetzen wir hier.
fn err(e: VaultError, lang: usize) -> JsValue {
    JsValue::from_str(&match e {
        VaultError::WrongPassword => "wrong-password".to_string(),
        VaultError::Io(s) | VaultError::Other(s) => match s.strip_prefix("Schlüsseldatei: ") { Some(rest) => format!("{}: {rest}", t("keyfile", lang)), None => s },
    })
}

/// Typen nennen Symbole wie „login“, die es in der Schrift nicht gibt. Gleiche Übersetzung wie `type_icon` in src/main.rs.
fn type_icon(name: &str) -> &'static str {
    let n = match name {
        "badge" | "id_card" => "badge_outlined",
        "health_and_safety" => "health_and_safety_outlined",
        "sticky_note_2" | "note" => "sticky_note_2_outlined",
        "shopping_bag" => "shopping_bag_outlined",
        "directions_car" => "directions_car_outlined",
        "home" => "home_outlined",
        "school" => "school_outlined",
        "work" => "work_outline",
        "local_library" => "local_library_outlined",
        "login" | "password" => "key",
        "vpn_key" => "vpn_key_outlined",
        "person" => "person_outline",
        "description" => "description_outlined",
        "loyalty" => "loyalty_outlined",
        "medical_services" => "medical_services_outlined",
        "local_hospital" => "local_hospital_outlined",
        "lock" => "lock_outline",
        "payments" => "payments_outlined",
        "account_balance_wallet" => "account_balance_wallet_outlined",
        "router" => "router_outlined",
        "folder" => "folder_outlined",
        x => x,
    };
    icons::icon(n)
}

/// Tresor öffnen (nur lesen). Rückgabe: JSON mit Kategorien, Ordnern und Einträgen (ohne Papierkorb).
#[wasm_bindgen]
pub fn open(name: &str, bytes: &[u8], password: &str, keyfile: Option<Vec<u8>>, lang: usize) -> Result<String, JsValue> {
    close();
    let lang = sprachen::sprache(lang);
    // Kleingedrucktes der Kartenbilder und Meldungen gemeinsamer Module in derselben Sprache
    i18n::SPRACHE.store(lang, std::sync::atomic::Ordering::Relaxed);
    let mut v = Vault::open_bytes_readonly(name, bytes, password, keyfile.filter(|k| !k.is_empty())).map_err(|e| err(e, lang))?;
    let (mut live, _) = v.entries();
    live.sort_by(|a, b| b.favorite.cmp(&a.favorite).then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase())));
    let types: Vec<CardType> = v.types().into_iter().map(|t| gemeinsam::als_karte(&v, t)).collect();
    let folders = v.folders();
    let archive = ablauf::archive_folders(&v, &folders);
    let o = Open { v, live, types, folders, archive, lang };
    let out = describe(&o);
    OPEN.with(|c| *c.borrow_mut() = Some(o));
    Ok(out)
}

/// Alles vergessen (Sperren).
/// Wappen aus der selbst geladenen Datei (app.js), nur im Speicher dieses Tabs. Angenommen wird nur ein PNG.
#[wasm_bindgen]
pub fn set_coat(code: &str, uri: &str) -> bool {
    let png = uri.strip_prefix("data:image/png;base64,").is_some_and(|b| !b.is_empty() && b.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/' | b'=')));
    if !png || !(1..=3).contains(&code.len()) || !code.bytes().all(|c| c.is_ascii_uppercase()) { return false; }
    doks::WAPPEN_MEM.lock().unwrap_or_else(|e| e.into_inner()).insert(code.into(), uri.into());
    true
}

#[wasm_bindgen]
pub fn clear_coats() { doks::WAPPEN_MEM.lock().unwrap_or_else(|e| e.into_inner()).clear(); }

#[wasm_bindgen]
pub fn close() { OPEN.with(|c| *c.borrow_mut() = None); }

/// Sprache umstellen (Index wie in `lang_list`: 0 = de, 1 = en, 2 = es, danach nachgeladene); liefert die Beschreibung neu.
#[wasm_bindgen]
pub fn relabel(lang: usize) -> Option<String> {
    OPEN.with(|c| c.borrow_mut().as_mut().map(|o| { o.lang = sprachen::sprache(lang); i18n::SPRACHE.store(o.lang, std::sync::atomic::Ordering::Relaxed); describe(o) }))
}

fn describe(o: &Open) -> String {
    let lang = o.lang;
    let cats: Vec<ablauf::Cat> = ablauf::categories(&o.v).into_iter().filter(|c| !c.hidden).collect();
    // Ablaufzustand und Kategorien je Eintrag
    let mut level: HashMap<&str, i32> = HashMap::new();
    let mut in_cat: HashMap<&str, Vec<String>> = HashMap::new();
    let entries: Vec<Value> = o.live.iter().map(|e| {
        let ty = type_of(o, &e.type_id);
        let st = ablauf::status(&ty, e, &o.archive);
        level.insert(&e.uuid, ablauf::level(st));
        let my_cats: Vec<String> = cats.iter().filter(|c| ablauf::cat_matches(c, e, &ty, st)).map(|c| c.id.clone()).collect();
        in_cat.insert(&e.uuid, my_cats.clone());
        entry_json(o, e, &ty, st, my_cats)
    }).collect();
    // Ordner: schlimmste Marke des Inhalts samt Unterordnern (Archiv meldet nichts)
    let below = |anc: &str, f: &str| -> bool {
        let mut cur = f.to_string();
        for _ in 0..32 {
            if cur == anc { return true; }
            match o.folders.iter().find(|x| x.uuid == cur) { Some(x) if !x.parent.is_empty() => cur = x.parent.clone(), _ => return false }
        }
        false
    };
    let folders: Vec<Value> = o.folders.iter().map(|f| {
        let (kind, val) = match f.icon.split_once(':') {
            Some(("bank", b)) => ("img", bank_logo(b).unwrap_or_default()),
            Some(("sym", s)) => ("glyph", type_icon(s).to_string()),
            _ if f.icon == "img" => ("img", f.icon_png.as_ref().map(|p| format!("data:image/png;base64,{}", b64(p))).unwrap_or_default()),
            _ => ("glyph", icons::icon("folder_outlined").to_string()),
        };
        let (kind, val) = if val.is_empty() { ("glyph", icons::icon("folder_outlined").to_string()) } else { (kind, val) };
        let warn = o.live.iter().filter(|e| below(&f.uuid, &e.folder)).map(|e| level.get(e.uuid.as_str()).copied().unwrap_or(0)).max().unwrap_or(0);
        json!({"uuid": f.uuid, "name": f.name, "parent": f.parent, "iconKind": kind, "icon": val, "bankMono": f.icon.starts_with("bank:"),
               "warn": warn, "archive": o.archive.contains(&f.uuid)})
    }).collect();
    let cats: Vec<Value> = cats.iter().map(|c| {
        let members: Vec<&Entry> = o.live.iter().filter(|e| in_cat.get(e.uuid.as_str()).is_some_and(|v| v.contains(&c.id))).collect();
        let warn = if c.id == ablauf::EXPIRING { members.iter().map(|e| level.get(e.uuid.as_str()).copied().unwrap_or(0)).max().unwrap_or(0) } else { 0 };
        json!({"id": c.id, "name": ablauf::cat_name(c, lang), "glyph": type_icon(&c.icon), "count": members.len(), "warn": warn})
    }).collect();
    json!({"name": o.v.name(), "cats": cats, "folders": folders, "entries": entries}).to_string()
}

fn entry_json(o: &Open, e: &Entry, ty: &CardType, st: Option<(bool, i64)>, cats: Vec<String>) -> Value {
    let lang = o.lang;
    // KeePass-Feldverweise und Platzhalter für Anzeige und Kopieren auflösen (der Leser speichert nichts).
    let (aufgeloest, verweise) = verweise::aufgeloest(&o.live, e);
    let e = &aufgeloest;
    let fields = all_fields(e, ty);
    // Ausweise, Pässe, Visa: Nummern wie auf dem Dokument („1. Name“, „4a …“), aus dessen Vorlage (14.13)
    let nummern = gemeinsam::feldnummern(ty, e);
    let mut rows: Vec<Value> = vec![];
    let mut notes = String::new();
    for g in types::group_order(&fields) {
        for f in fields.iter().filter(|f| f.group == g && !INTERNAL_KEYS.contains(&f.key.as_str()) && !totp::is_otp_key(&f.key)) {
            let Some(raw) = e.get(&f.key).filter(|v| !v.trim().is_empty()) else { continue };
            // Notizen stehen in einem eigenen Block neben bzw. unter den Details.
            if f.key == "Notes" { notes = raw.to_string(); continue; }
            let mut kind = match f.kind.as_str() { "link" | "url" => "url", "email" => "email", "phone" => "phone", "multiline" => "multiline", _ => "text" }.to_string();
            if f.key == "URL" { kind = "url".into(); }
            // Textfeld mit Webadresse (z. B. „Banking-App“ mit Play-Store-Link): wie ein Link öffnen
            if kind == "text" && !f.protected && { let r = raw.trim().to_ascii_lowercase(); (r.starts_with("https://") || r.starts_with("http://")) && !r.contains(' ') } { kind = "url".into(); }
            if raw.trim().starts_with("androidapp://") { kind = "text".into(); }
            let copy = klickfeld::reiner_wert(&f.kind, &f.key, raw);
            let mut target = String::new();
            // Verknüpftes Konto/Karte: Sprung zum Eintrag gleichen Titels
            if f.key == "Linked Account" {
                if let Some(x) = o.live.iter().find(|x| x.uuid != e.uuid && x.title.trim().eq_ignore_ascii_case(raw.trim())) { kind = "entry".into(); target = x.uuid.clone(); }
            }
            let mut label = gemeinsam::nummeriert(&nummern, &f.key, &field_label(f, lang));
            // Aufgelöster Verweis: dezent an der Bezeichnung kennzeichnen
            if let Some(b) = verweise.get(&f.key) { label = format!("{label} · {}", t(if b.fehler { "refBrokenShort" } else { "refShort" }, lang)); }
            rows.push(json!({"key": f.key, "label": label, "value": copy, "shown": display(f, raw, lang), "secret": f.protected, "kind": kind,
                             "mono": matches!(f.kind.as_str(), "pan" | "iban" | "bic"), "group": g, "groupLabel": t_or(&format!("group_{g}"), &g, lang),
                             "warn": ablauf::field_warn(ty, e, &f.key, raw, st, lang), "target": target}));
        }
    }
    // Passkey aus KeePassXC: lesbare Angabe; der private Schlüssel wird nie gezeigt oder kopiert.
    if let Some((rp, user)) = verweise::passkey(e) {
        let site = if rp.is_empty() { t("passkeyUnknownSite", lang) } else { rp };
        let v = if user.is_empty() { tf("passkeyFor", lang, &[("site", &site)]) } else { tf("passkeyForUser", lang, &[("site", &site), ("user", &user)]) };
        rows.push(json!({"key": "Passkey", "label": t("passkey", lang), "value": v, "shown": v, "secret": false, "kind": "text", "mono": false,
                         "group": "passkey", "groupLabel": t("passkey", lang), "warn": "", "target": ""}));
    }
    // Vielfliegerkonto: Vorteile der Stufe, Allianz und nächste Stufe aus den eingebauten Programmdaten
    if ty.id == "frequent_flyer" {
        let get = |k: &str| e.get(k).map(String::from);
        for (n, (label, v)) in vielflieger::vorteil_zeilen(&get, &|k: &str, a: &[(&str, &str)]| tf(k, lang, a)).into_iter().enumerate() {
            rows.push(json!({"key": format!("ff:{n}"), "label": label, "value": v, "shown": v, "secret": false, "kind": "multiline", "mono": false,
                             "group": "ff", "groupLabel": t("ffBenefitsHead", lang), "warn": "", "target": ""}));
        }
    }
    // ESTA: was heute gilt und die Regeln dazu, wie am PC
    if esta::ist_esta(e) {
        for (n, z) in esta::zeilen(e, &o.live, ablauf::today(), &|k: &str, a: &[(&str, &str)]| tf(k, lang, a)).into_iter().enumerate() {
            rows.push(json!({"key": format!("esta:{n}"), "label": z.label, "value": z.wert, "shown": z.wert, "secret": false, "kind": if z.url { "url" } else { "multiline" }, "mono": false,
                             "group": "esta", "groupLabel": tf("estaHead", lang, &[("date", esta::STAND)]), "warn": z.warn, "target": ""}));
        }
    }
    // Bankkarte ↔ Konto-Karte mit GiroCode (gleiche IBAN): Verknüpfung direkt hinter der IBAN (13.2)
    let links = gemeinsam::giro_links(&o.live, e, ty, &|id| type_of(o, id).is_payment_card);
    let at = rows.iter().position(|r| r["key"] == "IBAN").map(|i| i + 1).unwrap_or(rows.len());
    for (k, (label, x)) in links.iter().enumerate() {
        let title = if x.title.trim().is_empty() { type_name(&type_of(o, &x.type_id), lang) } else { x.title.clone() };
        let g = rows.get(at.saturating_sub(1)).map(|r| r["group"].clone()).unwrap_or_else(|| json!("account_secrets"));
        let gl = rows.get(at.saturating_sub(1)).map(|r| r["groupLabel"].clone()).unwrap_or_else(|| json!(t_or("group_account_secrets", "account_secrets", lang)));
        rows.insert(at + k, json!({"key": format!("giro:{}", x.uuid), "label": t(label, lang), "value": title, "shown": title, "secret": false, "kind": "entry",
                                   "mono": false, "group": g, "groupLabel": gl, "warn": "", "target": x.uuid}));
    }
    // Zwei-Faktor-Code statt der Felder mit dem Geheimnis: hinter dem Passwort (gleiche Gruppe), sonst eigene Gruppe am Ende.
    // Den Code selbst holt die Seite jede Sekunde über `totp_now`.
    if totp::from_values(&e.values).is_some() {
        let at = ["Password", "UserName"].iter().find_map(|k| rows.iter().position(|r| r["key"] == *k));
        let (g, gl) = match at {
            Some(i) => (rows[i]["group"].clone(), rows[i]["groupLabel"].clone()),
            None => (json!("totp"), json!(t("totpHead", lang))),
        };
        let at = at.map(|i| i + 1).unwrap_or(rows.len());
        rows.insert(at, json!({"key": totp::KEY_OTP, "label": t("field_totp", lang), "value": "", "shown": "", "secret": false, "kind": "totp",
                               "mono": true, "group": g, "groupLabel": gl, "warn": "", "target": e.uuid}));
    }
    // Reisepass: eingetragene Visa als Tabelle (Land, Art, Gültig, Seite/Foto, Einreisen; abgelaufene rot), 14.6
    let pass = gemeinsam::ist_pass(ty, e);
    let visas: Vec<Value> = if pass {
        gemeinsam::visa_zeilen(&o.live, e.get("Document Number").unwrap_or(""), lang).into_iter().map(|(z, x)| {
            let xs = ablauf::status(&type_of(o, &x.type_id), x, &o.archive);
            let warn = if z.abgelaufen { String::new() } else { ablauf::badge(x, xs, lang) };
            json!({"uuid": z.uuid, "land": z.land, "art": z.art, "gueltig": z.gueltig, "seite": z.seite, "einreisen": z.einreisen,
                   "foto": gemeinsam::seitenfoto(x), "abgelaufen": z.abgelaufen, "warn": warn, "title": x.title})
        }).collect()
    } else { vec![] };
    // Gespeichertes Foto der Datenseite (Visum: der Visumseite), 14.17
    let page_photo = gemeinsam::seitenfoto_label(ty).and_then(|l| gemeinsam::seitenfoto(e).map(|n| json!({"name": n, "label": t(l, lang)})));
    // Ausweise und Pässe: MRZ aus den Feldern berechnet, mit Prüfung der Prüfziffern
    let mrz = mrz_of(e, ty);
    let (mrz_svg, mrz_text, mrz_bad) = if mrz.is_empty() { (String::new(), String::new(), false) } else {
        let refs: Vec<&str> = mrz.iter().map(String::as_str).collect();
        let checks = doks::mrz::verify(&refs).map(|c| (c.iter().filter(|x| **x).count(), c.len()));
        let text = match checks { Some((ok, n)) if ok == n => tf("mrzChecksOk", lang, &[("n", &n.to_string())]), Some(_) => t("mrzChecksBad", lang), None => String::new() };
        (doks::mrz_strip_svg(&mrz, "#1f9d55", "currentColor"), text, checks.is_some_and(|(ok, n)| ok != n))
    };
    // Kunden- und Mitgliedskarten: „Code abspielen“ (Vollbild) statt „QR-Code groß zeigen“
    let code = code_of(e, ty, lang);
    let qr = if code.is_some() { None } else { qr_of(e, ty, lang).map(|(title, _)| title) };
    let app = (ty.id == "payment_service").then(|| e.get("URL").filter(|u| !u.trim().is_empty()).map(String::from)
        .or_else(|| provider_web(e.get("Provider").unwrap_or("")).map(String::from))).flatten();
    let is_card = ty.show_as_card || e.design.is_some();
    let special = gemeinsam::sonderkarte(&ty.id);
    let portrait = is_card && ((!special && design_for(e, ty).orientation == design::Orientation::Portrait) || codekarte::hochkant(e, ty));
    let (banner, red) = ablauf::banner(ty, e, st, lang);
    let modified = chrono::Local.from_utc_datetime(&e.modified).format(i18n::datumsformat(lang)).to_string();
    let title = if e.title.trim().is_empty() { t("untitled", lang) } else { e.title.clone() };
    json!({"uuid": e.uuid, "title": title, "type": e.type_id, "typeName": type_name(ty, lang), "glyph": type_icon(&ty.icon),
           "isCard": is_card, "special": special, "portrait": portrait,
           "hasNumber": !special && (e.get("Card Number").is_some() || e.get("CVV").is_some()),
           "folder": e.folder, "path": folder_path(&o.folders, &e.folder), "favorite": e.favorite, "tags": e.tags,
           "user": if is_card { "" } else { e.get("UserName").unwrap_or("") },
           "modified": tf("modifiedOn", lang, &[("date", &modified)]), "attachments": e.attachments, "fields": rows, "notes": notes,
           "cats": cats, "warn": ablauf::level(st), "badge": ablauf::badge(e, st, lang), "banner": banner, "bannerRed": red,
           "isPassport": pass, "visas": visas, "pagePhoto": page_photo, "mrz": mrz.join("\n"), "mrzSvg": mrz_svg, "mrzText": mrz_text, "mrzBad": mrz_bad, "qr": qr, "code": code, "app": app})
}

/// Kartenbild als SVG-Text. `mode`: 0 = alles zeigen, 1 = Nummer und Prüfnummer verdeckt,
/// 2 = diskrete Kachel (Pass als Umschlag, Inhaber und Daten verdeckt, QR-Codes weg).
#[wasm_bindgen]
pub fn card_svg(uuid: &str, back: bool, mode: u8) -> Option<String> {
    OPEN.with(|c| {
        let b = c.borrow();
        let o = b.as_ref()?;
        let e = o.live.iter().find(|e| e.uuid == uuid)?;
        let ty = type_of(o, &e.type_id);
        if let Some(svg) = special_svg(o, e, &ty, back, mode == 2) { return Some(svg); }
        let d = design_for(e, &ty);
        let mut face = face_of(e, &ty, mode >= 1 && !back);
        if mode == 2 { mask_face(&mut face); }
        let logos = logos_for(&d, face.network.as_deref());
        let bg = d.background_image_ref.as_deref().and_then(|r| r.strip_prefix("attachment:"))
            .and_then(|n| o.v.attachment(uuid, n).map(|b| data_uri(n, &b)));
        Some(card::design_to_svg(&d, &face, back, None, &logos, bg.as_deref()))
    })
}

/// Klick auf die Karte: `naehe` = [[Kennung, Text, Abstand], …] der Texte am Klickpunkt. Liefert {"label", "value"} des
/// Datenfelds dort oder None (dann dreht sich die Karte).
#[wasm_bindgen]
pub fn card_field(uuid: &str, naehe: &str) -> Option<String> {
    OPEN.with(|c| {
        let b = c.borrow();
        let o = b.as_ref()?;
        let roh = o.live.iter().find(|e| e.uuid == uuid)?;
        let (e, _) = verweise::aufgeloest(&o.live, roh);
        let ty = type_of(o, &e.type_id);
        let mut felder: Vec<klickfeld::Feld> = all_fields(&e, &ty).iter()
            .filter(|f| klickfeld::anklickbar(&f.kind, &f.key) && !INTERNAL_KEYS.contains(&f.key.as_str()) && !totp::is_otp_key(&f.key))
            .filter_map(|f| Some(klickfeld::Feld { key: f.key.clone(), label: field_label(f, o.lang), wert: klickfeld::reiner_wert(&f.kind, &f.key, e.get(&f.key)?), geheim: f.protected }))
            .collect();
        let mrz = mrz_of(&e, &ty);
        if !mrz.is_empty() { felder.push(klickfeld::Feld { key: "MRZ".into(), label: "MRZ".into(), wert: mrz.join("\n"), geheim: false }); }
        let naehe: Vec<klickfeld::Kasten> = serde_json::from_str(naehe).ok()?;
        klickfeld::finden(naehe, &felder, !gemeinsam::sonderkarte(&ty.id)).map(|f| json!({"label": f.label, "value": f.wert}).to_string())
    })
}

/// QR-Code des Eintrags (WLAN, Empfangs-QR, Code der Allzweck- bzw. Mitgliedskarte) als SVG zum Großzeigen.
#[wasm_bindgen]
pub fn qr_svg(uuid: &str) -> Option<String> {
    OPEN.with(|c| {
        let b = c.borrow();
        let o = b.as_ref()?;
        let e = o.live.iter().find(|e| e.uuid == uuid)?;
        let (_, data) = qr_of(e, &type_of(o, &e.type_id), o.lang)?;
        let code = qrcode::QrCode::with_error_correction_level(data.as_bytes(), qrcode::EcLevel::M).ok()?;
        let n = code.width();
        let q = 4;
        let total = n + 2 * q;
        let mut p = String::new();
        for (i, c) in code.to_colors().iter().enumerate() {
            if *c == qrcode::Color::Dark { let _ = write!(p, "M{} {}h1v1h-1z", q + i % n, q + i / n); }
        }
        Some(format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {total} {total}\" shape-rendering=\"crispEdges\"><rect width=\"{total}\" height=\"{total}\" fill=\"#fff\"/><path d=\"{p}\" fill=\"#000\"/></svg>"))
    })
}

/// Aktueller Zwei-Faktor-Code des Eintrags als JSON {"code": "123456", "shown": "123 456", "left": 17, "period": 30}.
#[wasm_bindgen]
pub fn totp_now(uuid: &str) -> Option<String> {
    OPEN.with(|c| {
        let b = c.borrow();
        let e = b.as_ref()?.live.iter().find(|e| e.uuid == uuid)?;
        let tp = totp::from_values(&e.values)?;
        let code = tp.code();
        Some(json!({"code": code, "shown": totp::group(&code), "left": tp.remaining(), "period": tp.period}).to_string())
    })
}

/// Kunden- bzw. Mitgliedskarte mit zeigbarem Code: Angaben für „Code abspielen“ (Titel, Unterzeile, Name, Nummer).
fn code_of(e: &Entry, ty: &CardType, lang: usize) -> Option<Value> {
    if !codekarte::ist_codekarte(&ty.id) { return None; }
    let g = |k: &str| e.get(k).unwrap_or("").trim().to_string();
    let f = { let f = g("Barcode Format"); if f.is_empty() { "qr".to_string() } else { f } };
    if !codekarte::abspielbar(&f, &g("Barcode Value")) { return None; }
    let titel = [g("Issuer"), e.title.trim().to_string()].into_iter().find(|x| !x.is_empty()).unwrap_or_else(|| type_name(ty, lang));
    let sub = [g("Product"), if e.title.trim() != titel { e.title.trim().to_string() } else { String::new() }].into_iter().find(|x| !x.is_empty()).unwrap_or_default();
    Some(json!({"title": titel, "sub": sub, "name": g("Cardholder"), "number": g(codekarte::nummer_feld(&ty.id)), "qr": f == "qr",
                "label": t("codePlay", lang), "hint": t("codePlayHint", lang), "close": t("codeCloseClick", lang)}))
}

/// „Code abspielen“: Code der Kunden- bzw. Mitgliedskarte als SVG in Bildpunkten (`w` × höchstens `h`), Module auf
/// ganze Bildpunkte gerundet, weißer Grund.
#[wasm_bindgen]
pub fn code_svg(uuid: &str, w: u32, h: u32) -> Option<String> {
    OPEN.with(|c| {
        let b = c.borrow();
        let o = b.as_ref()?;
        let e = o.live.iter().find(|e| e.uuid == uuid)?;
        let ty = type_of(o, &e.type_id);
        if !codekarte::ist_codekarte(&ty.id) { return None; }
        let f = e.get("Barcode Format").map(str::trim).filter(|f| !f.is_empty()).unwrap_or("qr");
        codekarte::abspiel_svg(f, e.get("Barcode Value")?, w.max(120), h.max(80)).map(|(svg, _)| svg)
    })
}

/// Anhang als data-URI (zum Anzeigen oder Herunterladen).
#[wasm_bindgen]
pub fn attachment(uuid: &str, name: &str) -> Option<String> {
    OPEN.with(|c| c.borrow().as_ref()?.v.attachment(uuid, name).map(|b| data_uri(name, &b)))
}

// ---------------------------------------------------------------- Sprachen
// Eingebaut sind de, en, es (Index 0–2); weitere Sprachen lädt der Nutzer als ARB-Datei nach (Index ab 3).
// Texte aus solchen Dateien sind fremde Daten: Die Oberfläche setzt sie nur als Text bzw. Attribut ein, nie als HTML.
// Umsetzung in sprachen.rs (nativ prüfbar: tests/sprachen.rs).

/// Übersetzter Text aus den Cardfold-Sprachdateien (Index wie in `lang_list`).
#[wasm_bindgen]
pub fn tr(key: &str, lang: usize) -> String { t(key, sprachen::sprache(lang)) }

/// Übersetzter Text mit Platzhaltern; `args` ist ein JSON-Objekt wie `{"name": "Français", "count": 12}`.
#[wasm_bindgen]
pub fn trf(key: &str, lang: usize, args: &str) -> String { sprachen::trf(key, lang, args) }

/// Verfügbare Sprachen als JSON `[{"code": "de", "name": "Deutsch"}, …]`; die Position ist der Sprachindex.
#[wasm_bindgen]
pub fn lang_list() -> String { sprachen::liste() }

/// Sprachindex zu einem Kürzel wie „es-PE“ (genau, sonst die Grundsprache); `undefined`, wenn es keine passende gibt.
#[wasm_bindgen]
pub fn lang_index(code: &str) -> Option<usize> { i18n::index(code) }

/// Sprachdatei (ARB) prüfen und übernehmen; Ergebnis als JSON (siehe `sprachen::laden`).
#[wasm_bindgen]
pub fn load_lang(text: &str, lang: usize) -> String { sprachen::laden(text, lang) }

/// Vorlage zum Übersetzen (ARB mit allen Schlüsseln, englischem Text als Wert und deutschem als Beschreibung).
#[wasm_bindgen]
pub fn template() -> String { i18n::vorlage() }

/// Symbolzeichen (Material Icons, Cardfold-Auswahl) nach Namen.
#[wasm_bindgen]
pub fn glyph(name: &str) -> String { icons::icon(name).to_string() }

