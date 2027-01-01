//! Kartenbilder auf dem Handy: Sonderkarten (Pass, Personalausweis, Führerschein, Aufenthaltstitel,
//! WLAN mit QR, Bezahldienst, Allzweckkarte) über die gemeinsamen Module `doks`, `vorlagen` und
//! `strichcode` – wie `special_image` in src/main.rs –, die Konto-Karte mit GiroCode über `gemeinsam`,
//! sonst die Bankkarte aus `card.rs`.
//! Dazu QR-Codes zum Großzeigen, die MRZ als Bild und das gedrehte Vollbild (quer).

use crate::card::{self, Face};
use crate::design::{CardDesign, Orientation, TextStyleKind};
use crate::types::{CardType, FieldDef, INTERNAL_KEYS};
use crate::vault::{Entry, Vault};
use crate::{doks, field_label, logos_for, type_name};
use std::collections::HashSet;
use std::fmt::Write as _;
use std::path::Path;

/// Alles, was zum Zeichnen einer Karte gebraucht wird; die SVG entsteht im Hauptfaden,
/// das Rastern (der teure Teil) im Hintergrund.
pub struct Bild {
    pub svg: String,
    /// Seitenverhältnis Breite/Höhe der SVG
    pub portrait: bool,
}

impl Bild {
    /// Rastern auf `px` Pixel an der langen Seite des Querformats.
    pub fn raster(&self, px: f64) -> Option<slint::SharedPixelBuffer<slint::Rgba8Pixel>> {
        let o = if self.portrait { Orientation::Portrait } else { Orientation::Landscape };
        let (w, h) = card::card_size_px(px, o);
        card::rasterize(&self.svg, w.round().max(1.0) as u32, h.round().max(1.0) as u32)
    }
}

/// Felder des Typs, eigene Zusatzfelder und übrige Werte ohne Definition (wie `all_fields` am PC).
pub fn all_fields(e: &Entry, t: &CardType) -> Vec<FieldDef> {
    let mut out = t.fields.clone();
    let mut known: HashSet<String> = t.fields.iter().map(|f| f.key.clone()).collect();
    for f in crate::types::parse_extra_fields(e.values.get(crate::types::EXTRA_FIELDS_KEY).map(String::as_str)) { if known.insert(f.key.clone()) { out.push(f); } }
    // Passkey-Felder (KPEX_PASSKEY_*) nie als Zusatzfeld; geschützt gespeicherte fremde Felder verdeckt.
    let mut rest: Vec<&String> = e.values.keys().filter(|k| !INTERNAL_KEYS.contains(&k.as_str()) && !known.contains(*k) && !crate::types::hidden_field(k)).collect();
    rest.sort();
    for k in rest { out.push(crate::types::orphan_field_of(k, e.protected.contains(k))); }
    out
}

pub fn data_uri(name: &str, bytes: &[u8]) -> String { crate::data_uri(name, bytes) }

/// Diskrete Kachel: Inhaber und Daten verdecken; mit `zero` Ziffern als 0 (wie `mask_face` am PC).
pub fn mask_face(f: &mut Face, zero: bool) {
    let dots = |s: &str| s.chars().map(|c| if c.is_alphanumeric() { '•' } else { c }).collect::<String>();
    if let Some(h) = f.holder.as_mut() { *h = dots(h); }
    let date = |s: &str| s.chars().map(|c| if c.is_ascii_digit() { if zero { '0' } else { '•' } } else { c }).collect::<String>();
    if let Some(x) = f.expiry.as_mut() { *x = date(x); }
    if let Some(x) = f.valid_from.as_mut() { *x = date(x); }
    if let Some(x) = f.iban.as_mut() { let keep: String = x.chars().rev().filter(|c| c.is_ascii_alphanumeric()).take(4).collect::<Vec<_>>().into_iter().rev().collect(); *x = format!("{} {keep}", if zero { "0000 0000 0000" } else { "•••• •••• ••••" }); }
    if zero {
        if let Some(n) = f.number.as_mut() {
            let digits: Vec<char> = n.chars().filter(|c| c.is_ascii_digit()).collect();
            if digits.len() >= 5 {
                let k = digits.len() - 4;
                *n = digits.iter().enumerate().map(|(i, c)| if i < k { '0' } else { *c }).collect();
                f.masked = false;
                f.cvv = f.cvv.as_ref().map(|c| "0".repeat(c.trim().chars().count().max(3)));
            }
        }
    }
}

/// Kartenbild eines Eintrags als SVG. `masked` = diskrete Kachel (Pass als Umschlag, Nummern verdeckt, QR weg).
/// `pending` = noch nicht gespeicherte Anhänge aus dem Editor (Foto, Logo).
#[allow(clippy::too_many_arguments)]
pub fn bild(v: Option<&Vault>, logo_dir: &Path, design: &CardDesign, e: &Entry, t: &CardType, back: bool, masked: bool, mask_zero: bool,
            style: Option<TextStyleKind>, pending: &[(String, Vec<u8>)]) -> Bild {
    if let Some(svg) = special_svg(v, logo_dir, e, t, back, masked, pending) { return Bild { svg, portrait: crate::codekarte::hochkant(e, t) }; }
    let mut face = crate::face_of(e, t, masked);
    if masked { mask_face(&mut face, mask_zero); }
    let logos = logos_for(logo_dir, design, face.network.as_deref());
    let bg = background(v, e, design, pending);
    Bild { svg: card::design_to_svg(design, &face, back, style, &logos, bg.as_deref()), portrait: design.side_orientation(back) == Orientation::Portrait }
}

fn attachment(v: Option<&Vault>, e: &Entry, name: &str, pending: &[(String, Vec<u8>)]) -> Option<String> {
    if let Some((_, b)) = pending.iter().find(|(n, _)| n == name) { return Some(data_uri(name, b)); }
    v?.attachment(&e.uuid, name).map(|b| data_uri(name, &b))
}

pub fn background(v: Option<&Vault>, e: &Entry, d: &CardDesign, pending: &[(String, Vec<u8>)]) -> Option<String> {
    let name = d.background_image_ref.as_deref()?.strip_prefix("attachment:")?;
    attachment(v, e, name, pending)
}

/// Sonderkarten zeichnet doks.rs, die Konto-Karte mit GiroCode `gemeinsam.rs` (None = normale Karte aus card.rs).
pub fn special_svg(v: Option<&Vault>, logo_dir: &Path, e: &Entry, t: &CardType, back: bool, masked: bool, pending: &[(String, Vec<u8>)]) -> Option<String> {
    if !crate::gemeinsam::sonderkarte(&t.id) { return None; }
    let get = |k: &str| e.get(k).map(String::from);
    let vals = doks::Values { get: &get };
    let labels = |k: &str| t.field(k).map(field_label).unwrap_or_else(|| crate::t_or(k, k));
    let look = || {
        let (base, text) = match (e.design.as_ref(), t.id.as_str()) {
            (Some(d), _) => (d.base.colors.clone(), d.text_color),
            (None, "wifi") => (vec![0xFF0F5E63, 0xFF0A3F43], 0xFFFFFFFF),
            (None, "payment_service") => (vec![], 0xFFFFFFFF),
            _ => (vec![0xFF37474F, 0xFF263238], 0xFFFFFFFF),
        };
        let own = e.design.as_ref().and_then(|d| d.bank_logo_ref.as_deref()).and_then(|r| r.strip_prefix("attachment:")).and_then(|n| attachment(v, e, n, pending));
        let logo = own.or_else(|| e.design.as_ref().and_then(|d| logos_for(logo_dir, d, None).bank));
        doks::Look { base, text, logo }
    };
    let photo = || -> Option<String> {
        let is_img = |n: &str| { let l = n.to_lowercase(); (l.starts_with("foto") || l.starts_with("photo") || l.starts_with("bild")) && (l.ends_with(".jpg") || l.ends_with(".jpeg") || l.ends_with(".png")) };
        if let Some((n, b)) = pending.iter().find(|(n, _)| is_img(n)) { return Some(data_uri(n, b)); }
        let n = e.attachments.iter().find(|n| is_img(n))?;
        v?.attachment(&e.uuid, n).map(|b| data_uri(n, &b))
    };
    if t.id == "bank_account" { return Some(crate::gemeinsam::giro_svg(e, &look(), back, masked, crate::sprache::aktuell())); }
    if crate::codekarte::ist_codekarte(&t.id) {
        let daten = crate::codekarte::daten(e, t, &look(), photo(), &labels);
        return Some(doks::special_svg(&doks::Special::Code { daten }, &vals, &labels, back, masked));
    }
    let photo_s;
    let special = match t.id.as_str() {
        "wifi" => doks::Special::Wifi { look: look() },
        "payment_service" => doks::Special::Payment { look: look(), logo: doks::payment_logo(true, &get, &|n| crate::logolager::logo_datei(logo_dir, n).map(|p| p.to_string_lossy().into_owned())) },
        "frequent_flyer" => {
            let name = if e.title.trim().is_empty() { crate::tr("type_frequentFlyer") } else { e.title.clone() };
            let logo = |n: &[String]| n.iter().find_map(|x| crate::logolager::logo_datei(logo_dir, x)).map(|p| p.to_string_lossy().into_owned());
            doks::Special::Flyer { flyer: crate::vielflieger::karte(&get, &name, &logo) }
        }
        "general_card" => {
            let (off, cols) = crate::types::general_layout(e.get(crate::types::F_LAYOUT));
            let rows = all_fields(e, t).into_iter()
                .filter(|f| !INTERNAL_KEYS.contains(&f.key.as_str()) && !matches!(f.key.as_str(), "Notes" | "Barcode Value" | "Barcode Format") && !off.contains(&f.key))
                .filter_map(|f| { let val = e.get(&f.key)?.trim().to_string(); (!val.is_empty()).then(|| (field_label(&f), if f.protected { "••••••".into() } else { val })) })
                .collect();
            let title = if e.title.trim().is_empty() { type_name(t) } else { e.title.clone() };
            let code = e.get("Barcode Value").map(|x| (e.get("Barcode Format").unwrap_or("").to_string(), x.to_string())).filter(|(f, _)| f != "none");
            doks::Special::General { title, rows, code, look: look(), cols }
        }
        _ => {
            let kind = doks::doc_kind(&t.id, e.get("Document Type"))?;
            photo_s = photo();
            doks::Special::Doc { kind, photo: photo_s.as_deref() }
        }
    };
    Some(doks::special_svg(&special, &vals, &labels, back, masked))
}

// ---- QR-Codes ---------------------------------------------------------------------------------

/// Welcher QR-Code zu einem Eintrag gehört (Titel, Inhalt); nie für Passwörter (wie `qr_of` am PC).
pub fn qr_of(e: &Entry, t: &CardType) -> Option<(String, String)> {
    let g = |k: &str| e.get(k).unwrap_or("").trim().to_string();
    match t.id.as_str() {
        // Firmennetze: kein QR-Code (WIFI:T:WPA2-EAP ist nicht genormt, iPhones lesen ihn nicht)
        "wifi" if !g("SSID").is_empty() && !doks::wifi_enterprise(&g("WiFi Security")) => Some((crate::tr("qrWifi"), doks::wifi_qr(&g("SSID"), &g("Password"), &g("WiFi Security"), g("Hidden Network") == "true"))),
        "payment_service" if !g("Receive QR").is_empty() => Some((crate::tr("qrReceive"), g("Receive QR"))),
        "general_card" | "membership" | "customer_card" | "frequent_flyer" if !g("Barcode Value").is_empty() && matches!(g("Barcode Format").as_str(), "" | "qr") => Some((crate::tr("qrCode"), g("Barcode Value"))),
        _ => None,
    }
}

/// QR-Code als SVG (quadratisch, weißer Rand).
pub fn qr_svg(data: &str, px: u32) -> Option<String> {
    let code = qrcode::QrCode::with_error_correction_level(data.as_bytes(), qrcode::EcLevel::M).ok()?;
    let n = code.width();
    let q = 4;
    let total = n + 2 * q;
    let mut p = String::new();
    for (i, c) in code.to_colors().iter().enumerate() {
        if *c == qrcode::Color::Dark { let _ = write!(p, "M{} {}h1v1h-1z", q + i % n, q + i / n); }
    }
    Some(format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{px}\" height=\"{px}\" viewBox=\"0 0 {total} {total}\" shape-rendering=\"crispEdges\"><rect width=\"{total}\" height=\"{total}\" fill=\"#fff\"/><path d=\"{p}\" fill=\"#000\"/></svg>"))
}

/// MRZ eines Ausweises/Passes aus seinen Feldern (leer bei anderen Typen, beim Führerschein und ohne Nummer).
pub fn mrz_of(e: &Entry, t: &CardType) -> Vec<String> {
    let Some(kind) = doks::doc_kind(&t.id, e.get("Document Type")) else { return vec![] };
    if e.get("Document Number").is_none() { return vec![]; }
    let get = |k: &str| e.get(k).map(String::from);
    doks::mrz_lines(kind, &doks::Values { get: &get })
}

/// MRZ als Bild mit grünen Prüfziffern; Rückgabe (Bild, Höhe/Breite).
pub fn mrz_image(lines: &[String], dark: bool, scale: f32) -> Option<(slint::Image, f32)> {
    if lines.is_empty() { return None; }
    let svg = doks::mrz_strip_svg(lines, if dark { "#7ee2a8" } else { "#0b7a3b" }, if dark { "#e6eceb" } else { "#1a1c1c" });
    let cols = lines.iter().map(|l| l.chars().count()).max().unwrap_or(30) as f64;
    let px = ((cols * 6.0 + 8.0) * 2.0 * scale as f64).round() as u32;
    let hgt = (((lines.len() as f64) * 11.0 + 6.0) * 2.0 * scale as f64).round() as u32;
    card::rasterize(&svg, px, hgt).map(|b| (slint::Image::from_rgba8_premultiplied(b), hgt as f32 / px as f32))
}

/// Bild um 90° im Uhrzeigersinn drehen (Vollbild quer auf dem hochkant gehaltenen Handy).
pub fn drehen(b: &slint::SharedPixelBuffer<slint::Rgba8Pixel>) -> slint::SharedPixelBuffer<slint::Rgba8Pixel> {
    let (w, h) = (b.width() as usize, b.height() as usize);
    let mut out = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(h as u32, w as u32);
    let src = b.as_slice();
    let dst = out.make_mut_slice();
    for y in 0..h {
        for x in 0..w {
            // (x, y) → (h - 1 - y, x)
            dst[x * h + (h - 1 - y)] = src[y * w + x];
        }
    }
    out
}

// ---- WLAN-QR (wie src/wlan.rs; dort hängen Windows-Teile daran) -------------------------------------

pub struct Wlan { pub ssid: String, pub password: Option<String>, pub security: String, pub hidden: bool }

/// WLAN-QR-Inhalt zerlegen (`WIFI:T:WPA;S:…;P:…;;`). Reihenfolge der Teile ist frei, `\` maskiert.
pub fn parse_wifi_qr(text: &str) -> Option<Wlan> {
    let rest = text.trim().strip_prefix("WIFI:").or_else(|| text.trim().strip_prefix("wifi:"))?;
    let mut parts: Vec<(String, String)> = vec![];
    let mut cur = String::new();
    let mut esc = false;
    for c in rest.chars() {
        if esc { cur.push(c); esc = false; continue; }
        match c {
            '\\' => esc = true,
            ';' => {
                if let Some((k, v)) = cur.split_once(':') { parts.push((k.trim().to_ascii_uppercase(), v.to_string())); }
                cur.clear();
            }
            _ => cur.push(c),
        }
    }
    if let Some((k, v)) = cur.split_once(':') { parts.push((k.trim().to_ascii_uppercase(), v.to_string())); }
    let get = |k: &str| parts.iter().find(|(a, _)| a == k).map(|(_, v)| v.clone());
    let ssid = get("S")?;
    if ssid.is_empty() { return None; }
    let security = match get("T").unwrap_or_default().to_ascii_uppercase().as_str() {
        "" | "NOPASS" => "none", "WEP" => "wep", "SAE" | "WPA3" => "wpa3", _ => "wpa2",
    }.to_string();
    let password = get("P").filter(|_| security != "none");
    let hidden = get("H").is_some_and(|h| h.eq_ignore_ascii_case("true"));
    Some(Wlan { ssid, password, security, hidden })
}

pub fn wifi_fill(e: &mut Entry, w: &Wlan) {
    if e.title.trim().is_empty() { e.title = w.ssid.clone(); }
    e.set("SSID", &w.ssid);
    if let Some(p) = &w.password { e.set("Password", p); }
    e.set("WiFi Security", &w.security);
    e.set("Hidden Network", if w.hidden { "true" } else { "false" });
}

/// QR-Codes in einem Bild (Bildschirmfoto) lesen; große Bilder zusätzlich verkleinert.
pub fn decode_qr_bytes(bytes: &[u8]) -> Result<Vec<String>, String> {
    let img = image::load_from_memory(bytes).map_err(|_| crate::tr("imageUnreadable"))?.to_luma8();
    let try_img = |g: &image::GrayImage| {
        let (w, h) = (g.width() as usize, g.height() as usize);
        let mut p = rqrr::PreparedImage::prepare_from_greyscale(w, h, |x, y| g.as_raw()[y * w + x]);
        p.detect_grids().into_iter().filter_map(|gr| gr.decode().ok().map(|(_, s)| s)).collect::<Vec<_>>()
    };
    let mut codes = try_img(&img);
    if codes.is_empty() && img.width().max(img.height()) > 1200 {
        let k = 1200.0 / img.width().max(img.height()) as f32;
        let small = image::imageops::resize(&img, (img.width() as f32 * k) as u32, (img.height() as f32 * k) as u32, image::imageops::FilterType::Triangle);
        codes = try_img(&small);
    }
    Ok(codes)
}

/// Graustufenbild aus Bildbytes (für die MRZ-Erkennung).
pub fn gray_of(bytes: &[u8]) -> Option<image::GrayImage> { image::load_from_memory(bytes).ok().map(|i| i.to_luma8()) }

/// Webseite eines Bezahldienstes zum Öffnen der App bzw. Seite (wie src/share.rs).
pub fn provider_web(id: &str) -> Option<&'static str> {
    Some(match id {
        "yape" => "https://www.yape.com.pe",
        "plin" => "https://www.plin.pe",
        "paypal" => "https://www.paypal.com",
        "wise" => "https://wise.com",
        "revolut" => "https://www.revolut.com",
        "bizum" => "https://bizum.es",
        "mbway" => "https://www.mbway.pt",
        "twint" => "https://www.twint.ch",
        "swish" => "https://www.swish.nu",
        "vipps" => "https://vippsmobilepay.com",
        "mercadopago" => "https://www.mercadopago.com",
        "nequi" => "https://www.nequi.com.co",
        "daviplata" => "https://www.daviplata.com",
        "zelle" => "https://www.zellepay.com",
        "venmo" => "https://venmo.com",
        "cashapp" => "https://cash.app",
        "alipay" => "https://www.alipay.com",
        _ => return None,
    })
}
