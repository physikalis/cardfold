//! Cardfold im Browser – nur lesen. Der Tresor wird ausschließlich im Speicher dieses Tabs
//! entschlüsselt; es gibt keinen Netzwerkcode und kein Speichern.

#[path = "../../src/design.rs"] #[allow(dead_code)] mod design;
#[path = "../../src/card.rs"] #[allow(dead_code)] mod card;
#[path = "../../src/templates.rs"] #[allow(dead_code)] mod templates;
#[path = "../../src/types.rs"] #[allow(dead_code)] mod types;
#[path = "../../src/vault.rs"] #[allow(dead_code)] mod vault;
#[path = "../../src/i18n.rs"] #[allow(dead_code)] mod i18n;
#[path = "../../src/icons.rs"] #[allow(dead_code)] mod icons;
#[path = "sync_stub.rs"] mod sync;

mod logos { include!(concat!(env!("OUT_DIR"), "/logos.rs")); }

use base64::Engine as _;
use design::CardDesign;
use serde_json::{json, Value};
use std::cell::RefCell;
use types::{CardType, FieldDef};
use vault::{Entry, Vault, VaultError};
use wasm_bindgen::prelude::*;

struct Open { v: Vault, live: Vec<Entry>, types: Vec<CardType>, lang: usize }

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

fn t(key: &str, lang: usize) -> String { i18n::tr(key, lang) }

fn field_label(f: &FieldDef, lang: usize) -> String {
    if let Some(k) = f.label_key.as_deref().filter(|k| i18n::has(k)) { return t(k, lang); }
    if let Some(c) = f.custom_label.as_deref().filter(|c| !c.trim().is_empty()) { return c.to_string(); }
    f.key.clone()
}

fn type_name(ty: &CardType, lang: usize) -> String {
    if let Some(k) = ty.name_key.as_deref().filter(|k| i18n::has(k)) { return t(k, lang); }
    if let Some(c) = ty.custom_name.as_deref().filter(|c| !c.trim().is_empty()) { return c.to_string(); }
    ty.id.clone()
}

fn t_or(k: &str, fallback: &str, lang: usize) -> String { if i18n::has(k) { t(k, lang) } else { fallback.to_string() } }

/// Anzeige wie am PC (Auswahlwerte übersetzt, Nummer gruppiert, Ja/Nein).
fn display(f: &FieldDef, v: &str, lang: usize) -> String {
    match f.kind.as_str() {
        "pan" => card::format_pan(v),
        "boolean" => t(if v == "true" { "yes" } else { "no" }, lang),
        "select" => match f.key.as_str() {
            "Network" | "Network 2" => t_or(&format!("network_{v}"), v, lang),
            "Card Kind" => t_or(&format!("cardKind_{v}"), v, lang),
            "Document Type" => t_or(&format!("docType_{v}"), v, lang),
            "Account Type" => t_or(&format!("accountType_{v}"), v, lang),
            "WiFi Security" => if v == "none" { t("wifiSecurity_none", lang) } else { v.to_uppercase() },
            "Barcode Format" => match v {
                "none" => t("barcode_none", lang), "code128" => "Code 128".into(), "ean13" => "EAN-13".into(), "qr" => "QR".into(),
                "pdf417" => "PDF417".into(), "aztec" => "Aztec".into(), "datamatrix" => "Data Matrix".into(), _ => v.into(),
            },
            _ => v.to_string(),
        },
        _ => v.to_string(),
    }
}

fn type_of(o: &Open, id: &str) -> CardType { o.types.iter().find(|t| t.id == id).cloned().unwrap_or_else(|| o.v.type_by_id(id)) }

fn design_for(e: &Entry, ty: &CardType) -> CardDesign {
    if let Some(d) = &e.design { return d.clone(); }
    TPL.with(|tpl| ty.default_design_id.as_deref().and_then(|id| tpl.design_by_id(id)).cloned()).unwrap_or_else(CardDesign::fallback)
}

fn face_of(e: &Entry, ty: &CardType, masked: bool) -> card::Face {
    let plain = |k: &str| e.get(k).map(str::trim).filter(|v| !v.is_empty()).map(String::from);
    let on_card = |k: &str| plain(k).filter(|_| ty.field(k).is_none_or(|f| f.show_on_card));
    card::Face { issuer: plain("Issuer"), product: plain("Product"), number: on_card("Card Number"), holder: on_card("Cardholder"),
                 expiry: on_card("Expiry"), valid_from: on_card("Valid From"), cvv: on_card("CVV"), network: plain("Network"), masked }
}

fn logos_for(d: &CardDesign, network: Option<&str>) -> card::Logos {
    let from_ref = |r: &Option<String>| r.as_deref().and_then(|r| r.strip_prefix("asset:logos/")).and_then(|n| logo_uri(n.trim_end_matches(".svg")));
    let bank = from_ref(&d.bank_logo_ref).or_else(|| {
        let p: Vec<&str> = d.id.split('.').collect();
        if p.len() >= 3 && p[0] == "bank" { logo_uri(match p[1] { "easybank-de" => "easybank", "amex-de" => "amex", "diners-pe" => "diners", x => x }) } else { None }
    });
    let network = from_ref(&d.network_logo_ref).or_else(|| network.and_then(logo_uri));
    card::Logos { bank, network }
}

fn bank_logo(bank: &str) -> Option<String> {
    TPL.with(|tpl| tpl.bank(bank).and_then(|b| b.products.iter().find_map(|p| logos_for(&p.design, None).bank)))
}

fn err(e: VaultError) -> JsValue {
    JsValue::from_str(&match e { VaultError::WrongPassword => "wrong-password".to_string(), VaultError::Io(s) | VaultError::Other(s) => s })
}

/// Tresor öffnen (nur lesen). Rückgabe: JSON mit Ordnern und Einträgen (ohne Papierkorb).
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
        x => x,
    };
    icons::icon(n)
}

#[wasm_bindgen]
pub fn open(name: &str, bytes: &[u8], password: &str, keyfile: Option<Vec<u8>>, lang: usize) -> Result<String, JsValue> {
    close();
    let mut v = Vault::open_bytes_readonly(name, bytes, password, keyfile.filter(|k| !k.is_empty())).map_err(err)?;
    let (live, _) = v.entries();
    let types = v.types();
    let o = Open { v, live, types, lang: lang.min(2) };
    let out = describe(&o);
    OPEN.with(|c| *c.borrow_mut() = Some(o));
    Ok(out)
}

/// Alles vergessen (Sperren).
#[wasm_bindgen]
pub fn close() { OPEN.with(|c| *c.borrow_mut() = None); }

/// Sprache umstellen (0 = de, 1 = en, 2 = es); liefert die Beschreibung neu.
#[wasm_bindgen]
pub fn relabel(lang: usize) -> Option<String> {
    OPEN.with(|c| c.borrow_mut().as_mut().map(|o| { o.lang = lang.min(2); describe(o) }))
}

fn describe(o: &Open) -> String {
    let lang = o.lang;
    let folders: Vec<Value> = o.v.folders().iter().map(|f| {
        let (kind, val) = match f.icon.split_once(':') {
            Some(("bank", b)) => ("img", bank_logo(b).unwrap_or_default()),
            Some(("sym", s)) => ("glyph", icons::icon(s).to_string()),
            _ if f.icon == "img" => ("img", f.icon_png.as_ref().map(|p| format!("data:image/png;base64,{}", b64(p))).unwrap_or_default()),
            _ => ("glyph", icons::icon("folder_outlined").to_string()),
        };
        let (kind, val) = if val.is_empty() { ("glyph", icons::icon("folder_outlined").to_string()) } else { (kind, val) };
        json!({"uuid": f.uuid, "name": f.name, "parent": f.parent, "iconKind": kind, "icon": val, "bankMono": f.icon.starts_with("bank:")})
    }).collect();
    let entries: Vec<Value> = o.live.iter().map(|e| {
        let ty = type_of(o, &e.type_id);
        let mut fields: Vec<Value> = vec![];
        let mut seen = std::collections::HashSet::new();
        for f in &ty.fields {
            seen.insert(f.key.clone());
            let Some(val) = e.get(&f.key).filter(|v| !v.trim().is_empty()) else { continue };
            let copyv = if f.kind == "pan" || f.kind == "iban" { val.replace(' ', "") } else { val.to_string() };
            fields.push(json!({"key": f.key, "label": field_label(f, lang), "value": copyv, "shown": display(f, val, lang), "secret": f.protected, "kind": f.kind, "group": f.group,
                               "groupLabel": t(&format!("group_{}", f.group), lang)}));
        }
        // Felder, die der Typ nicht kennt (z. B. aus KeePassXC), trotzdem zeigen
        let mut extra: Vec<(&String, &String)> = e.values.iter().filter(|(k, v)| !seen.contains(*k) && !v.trim().is_empty() && !k.starts_with("cardfold.") && *k != "Title").collect();
        extra.sort();
        for (k, v) in extra {
            let secret = k == "Password" || k.to_lowercase().contains("pin") || k.to_lowercase().contains("cvv");
            let label = match k.as_str() { "UserName" => t("field_userName", lang), "Password" => t("field_password", lang), "URL" => t("field_url", lang), "Notes" => t("field_notes", lang), _ => k.clone() };
            let label = if label.starts_with("field_") { k.clone() } else { label };
            fields.push(json!({"key": k, "label": label, "value": v, "secret": secret, "kind": if k == "Notes" { "multiline" } else { "text" }, "group": "other", "groupLabel": t("group_other", lang)}));
        }
        let d = if ty.show_as_card { Some(design_for(e, &ty)) } else { None };
        json!({"uuid": e.uuid, "title": e.title, "type": e.type_id, "typeName": type_name(&ty, lang), "glyph": type_icon(&ty.icon),
               "isCard": ty.show_as_card, "portrait": d.as_ref().is_some_and(|d| d.orientation == design::Orientation::Portrait),
               "folder": e.folder, "favorite": e.favorite, "modified": e.modified.format("%d.%m.%Y").to_string(), "tags": e.tags,
               "attachments": e.attachments, "fields": fields})
    }).collect();
    json!({"name": o.v.name(), "folders": folders, "entries": entries}).to_string()
}

/// Kartenbild als SVG-Text. `masked` verdeckt Nummer und Prüfnummer auf der Vorderseite.
#[wasm_bindgen]
pub fn card_svg(uuid: &str, back: bool, masked: bool) -> Option<String> {
    OPEN.with(|c| {
        let b = c.borrow();
        let o = b.as_ref()?;
        let e = o.live.iter().find(|e| e.uuid == uuid)?;
        let ty = type_of(o, &e.type_id);
        let d = design_for(e, &ty);
        let face = face_of(e, &ty, masked && !back);
        let logos = logos_for(&d, face.network.as_deref());
        let bg = d.background_image_ref.as_deref().and_then(|r| r.strip_prefix("attachment:"))
            .and_then(|n| o.v.attachment(uuid, n).map(|b| format!("data:{};base64,{}", mime_of(n), b64(&b))));
        Some(card::design_to_svg(&d, &face, back, None, &logos, bg.as_deref()))
    })
}

/// Anhang als data-URI (zum Anzeigen oder Herunterladen).
#[wasm_bindgen]
pub fn attachment(uuid: &str, name: &str) -> Option<String> {
    OPEN.with(|c| c.borrow().as_ref()?.v.attachment(uuid, name).map(|b| format!("data:{};base64,{}", mime_of(name), b64(&b))))
}

/// Übersetzter Text aus den Cardfold-Sprachdateien.
#[wasm_bindgen]
pub fn tr(key: &str, lang: usize) -> String { t(key, lang.min(2)) }

/// Symbolzeichen (Material Icons, Cardfold-Auswahl) nach Namen.
#[wasm_bindgen]
pub fn glyph(name: &str) -> String { icons::icon(name).to_string() }
