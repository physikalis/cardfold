//! Rendert Material für die Übersichts-Varianten (diskrete Ansicht): je Karte eine neutrale Kachel
//! (Design + Logos, ohne Nummer/Inhaber/Datum), eine offene Vorderseite und das Banklogo klein.
//! Aufruf: uebersicht <tresor.kdbx> <ausgabeordner>, Passwort in CARDFOLD_PW, Logos in CARDFOLD_LOGOS.
#[path = "../i18n.rs"] #[allow(dead_code)] mod i18n;
#[path = "../design.rs"] #[allow(dead_code)] mod design;
#[path = "../card.rs"] #[allow(dead_code)] mod card;
#[path = "../strichcode.rs"] #[allow(dead_code)] mod strichcode;
#[path = "../templates.rs"] #[allow(dead_code)] mod templates;
#[path = "../types.rs"] #[allow(dead_code)] mod types;
#[path = "../vault.rs"] #[allow(dead_code)] mod vault;
#[path = "../sync.rs"] #[allow(dead_code)] mod sync;
#[path = "../i18n.rs"] #[allow(dead_code)] mod i18n;

use std::path::Path;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let out = Path::new(&a[2]);
    std::fs::create_dir_all(out).unwrap();
    let pw = std::env::var("CARDFOLD_PW").expect("CARDFOLD_PW");
    let logo_dir = std::env::var("CARDFOLD_LOGOS").unwrap_or(r"D:\icke\softwareprojekte\cardfold\assets\brand\logos".into());
    let ld = Path::new(&logo_dir);
    let tpl = templates::Templates::load();
    let mut v = vault::Vault::open(Path::new(&a[1]), &pw).expect("Tresor");
    let (mut live, _) = v.entries();
    live.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    let f = |n: &str| { let p = ld.join(format!("{n}.svg")); p.exists().then(|| p.to_string_lossy().replace('\\', "/")) };
    let mut meta = vec![];
    for (i, e) in live.iter().enumerate() {
        let t = v.type_by_id(&e.type_id);
        let is_card = t.show_as_card || e.design.is_some();
        let mut m = serde_json::json!({"i": i, "title": e.title, "card": is_card, "user": e.get("UserName").unwrap_or("")});
        let label = |f: &types::FieldDef| f.label_key.as_deref().filter(|k| i18n::has(k)).map(|k| i18n::tr(k, 0))
            .or_else(|| f.custom_label.clone().filter(|c| !c.trim().is_empty())).unwrap_or_else(|| f.key.clone());
        let mut fields: Vec<serde_json::Value> = t.fields.iter().filter_map(|f| e.get(&f.key).map(str::trim).filter(|v| !v.is_empty()).map(|v|
            serde_json::json!({"key": f.key, "label": label(f), "value": v, "kind": f.kind, "protected": f.protected, "group": f.group,
                               "group_label": i18n::tr(&format!("group_{}", f.group), 0)}))).collect();
        let mut extra: Vec<(&String, &String)> = e.values.iter().filter(|(k, v)| t.field(k).is_none() && k.as_str() != "Title" && !v.trim().is_empty()).collect();
        extra.sort();
        for (k, v) in extra { fields.push(serde_json::json!({"key": k, "label": k, "value": v, "kind": "text", "protected": false, "group": "other", "group_label": i18n::tr("group_other", 0)})); }
        m["fields"] = fields.into();
        if is_card {
            let d = e.design.clone().or_else(|| t.default_design_id.as_deref().and_then(|id| tpl.design_by_id(id)).cloned()).unwrap_or_else(design::CardDesign::fallback);
            let plain = |k: &str| e.get(k).map(str::trim).filter(|v| !v.is_empty()).map(String::from);
            let network = plain("Network");
            let from_ref = |r: &Option<String>| r.as_deref().and_then(|r| r.strip_prefix("asset:logos/")).and_then(|n| f(n.trim_end_matches(".svg")));
            let bank = from_ref(&d.bank_logo_ref).or_else(|| {
                let p: Vec<&str> = d.id.split('.').collect();
                if p.len() >= 3 && p[0] == "bank" { f(match p[1] { "easybank-de" => "easybank", "amex-de" => "amex", "diners-pe" => "diners", x => x }) } else { None }
            });
            let logos = card::Logos { bank: bank.clone(), network: from_ref(&d.network_logo_ref).or_else(|| network.as_deref().and_then(f)), ..Default::default() };
            let neutral = card::Face { issuer: plain("Issuer"), product: plain("Product"), network: network.clone(), masked: true, ..Default::default() };
            let open = card::Face { issuer: plain("Issuer"), product: plain("Product"), number: plain("Card Number"), holder: plain("Cardholder"),
                                    expiry: plain("Expiry"), valid_from: plain("Valid From"), cvv: plain("CVV"), network, masked: false, ..Default::default() };
            for (name, face, w, back) in [("kachel", &neutral, 300.0, false), ("offen", &open, 560.0, false), ("vorne", &open, 440.0, false), ("rueck", &open, 440.0, true)] {
                let svg = card::design_to_svg(&d, face, back, None, &logos, None);
                let (pw, ph) = card::card_size_px(w, d.orientation);
                let buf = card::rasterize(&svg, pw.round() as u32, ph.round() as u32).unwrap();
                std::fs::write(out.join(format!("{i}_{name}.rgba")), buf.as_bytes()).unwrap();
                m[format!("{name}_size")] = serde_json::json!([pw.round() as u32, ph.round() as u32]);
            }
            m["bg"] = serde_json::json!(card::rgb_hex(card::average_color(&d.base)));
            let kind = if bank.is_some() { "bank" } else { "netz" };
            if let Some(b) = bank.as_ref().or(logos.network.as_ref()) {
                let svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"224\" height=\"80\" viewBox=\"0 0 224 80\"><image xlink:href=\"{b}\" x=\"0\" y=\"0\" width=\"224\" height=\"80\" preserveAspectRatio=\"xMidYMid meet\"/></svg>");
                if let Some(buf) = card::rasterize(&svg, 224, 80) { std::fs::write(out.join(format!("{i}_logo.rgba")), buf.as_bytes()).unwrap(); m["logo"] = kind.into(); }
            }
        }
        meta.push(m);
    }
    std::fs::write(out.join("meta.json"), serde_json::to_string_pretty(&meta).unwrap()).unwrap();
    println!("{} Einträge", meta.len());
}
