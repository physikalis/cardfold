//! Kunden- und Mitgliedskarten mit QR- oder Strichcode (Kartentypen „customer_card“ und „membership“).
//! Vier Gestaltungen nach den freigegebenen Entwürfen (src/code_karten_entwurf.rs):
//! - Kundenkarte: farbiges Kopfband mit Logo bzw. Kürzel-Marke, großes weißes Codefeld, Inhaber und Nummer;
//! - Mitgliedsausweis: Kopfband, Foto, Name/Nummer/gültig bis, QR rechts, Fußband in zarter Tönung;
//! - App-Code-Karte (hochkant): wie der Code-Bildschirm einer Kundenkarten-App;
//! - Strichcode-Karte: weiße Karte, der Code nimmt fast die ganze Fläche ein.
//!
//! Hausfarbe frei wählbar (Feld „Brand Color“), Logo aus der vorhandenen Logo-Logik (`Look::logo`), sonst
//! eine Kürzel-Marke. Diskrete Kachel: Nummer gekürzt, Code nur angedeutet (nicht lesbar).
//! Dazu das Bild für „Code abspielen“ (Code maximal groß auf weißem Grund).
//! Gemeinsam für PC, Handy und Leser (eingebunden über `#[path]`).

use crate::doks::{darker, hex, lighter, lum, Doc, Look, CARD_H, CARD_W};
use crate::types::CardType;
use crate::vault::Entry;
use std::fmt::Write as _;

const DUNKEL: &str = "#1b1f23";
const GRAU: &str = "#5f6b76";

/// Kartentypen mit dieser Darstellung.
pub fn ist_codekarte(type_id: &str) -> bool { matches!(type_id, "customer_card" | "membership") }

/// Auswahl der Hausfarbe (Feld „Brand Color“; freie Eingabe als #RRGGBB möglich).
pub const FARBEN: [(&str, u32); 12] = [
    ("green", 0x1E7A5A), ("teal", 0x0F5E73), ("blue", 0x1F4F8F), ("navy", 0x283593), ("purple", 0x6A3FA0), ("red", 0x962B36),
    ("orange", 0xD9661F), ("yellow", 0xF2C200), ("brown", 0x6D4C41), ("grey", 0x455A64), ("black", 0x1B1F23), ("white", 0xF4F5F6),
];

/// Hausfarbe aus dem Feldwert (Name aus [`FARBEN`] oder #RRGGBB).
pub fn farbe_von(v: &str) -> Option<u32> {
    let v = v.trim();
    if let Some((_, c)) = FARBEN.iter().find(|(n, _)| n.eq_ignore_ascii_case(v)) { return Some(*c); }
    // Die Auswahl speichert die Bezeichnung in der Sprache der Oberfläche („Braun“, „marrón“ …).
    if let Some((_, c)) = FARBEN.iter().find(|(n, _)| (0..3).any(|l| crate::i18n::tr(&format!("brandColor_{n}"), l).eq_ignore_ascii_case(v))) { return Some(*c); }
    let h = v.strip_prefix('#').unwrap_or(v);
    (h.len() == 6).then(|| u32::from_str_radix(h, 16).ok()).flatten()
}

/// Gestaltung (Feld „Code Design“).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Gestaltung { Kunde, Mitglied, App, Strich }

impl Gestaltung {
    pub fn von(type_id: &str, v: Option<&str>) -> Self {
        match v.map(str::trim) {
            Some("customer") => Gestaltung::Kunde,
            Some("member") => Gestaltung::Mitglied,
            Some("app") => Gestaltung::App,
            Some("barcode") => Gestaltung::Strich,
            _ if type_id == "membership" => Gestaltung::Mitglied,
            _ => Gestaltung::Kunde,
        }
    }
}

/// Hochkant gezeichnet (App-Code-Karte)?
pub fn hochkant(e: &Entry, t: &CardType) -> bool {
    ist_codekarte(&t.id) && Gestaltung::von(&t.id, e.get("Code Design")) == Gestaltung::App
}

/// Feld mit der Nummer der Karte.
pub fn nummer_feld(type_id: &str) -> &'static str { if type_id == "membership" { "Member Number" } else { "Customer Number" } }

/// Alles, was eine Code-Karte zeigt (aus dem Eintrag zusammengestellt, Beschriftungen schon übersetzt).
#[derive(Clone, Debug)]
pub struct Daten {
    pub gestaltung: Gestaltung,
    pub farbe: u32,
    pub logo: Option<String>,
    pub foto: Option<String>,
    pub einrichtung: String,
    pub kuerzel: String,
    pub titel: String,
    pub inhaber: String,
    pub inhaber_etikett: String,
    pub nummer: String,
    pub nummer_etikett: String,
    pub gueltig: String,
    pub gueltig_etikett: String,
    /// Inhalt und Art des Codes („qr“, „ean13“, „ean8“, „upca“, „code128“, „code39“; „none“ = ohne Code)
    pub code: String,
    pub format: String,
    pub fuss_links: String,
    pub fuss_rechts: String,
    /// Rückseite: weitere Angaben (Bezeichnung, Wert), Hinweise, Servicenummer
    pub zeilen: Vec<(String, String)>,
    pub hinweise: Vec<String>,
    pub service: String,
    pub unterschrift: String,
    pub scan_hinweis: String,
}

/// Kürzel für die Marke: Anfangsbuchstaben der ersten beiden Wörter, sonst die ersten beiden Buchstaben.
pub fn kuerzel(name: &str) -> String {
    let w: Vec<&str> = name.split(|c: char| c.is_whitespace() || c == '-').filter(|w| w.chars().next().is_some_and(|c| c.is_alphanumeric())).collect();
    let k: String = if w.len() >= 2 { w.iter().take(2).filter_map(|x| x.chars().next()).collect() } else { name.chars().filter(|c| c.is_alphanumeric()).take(2).collect() };
    k.to_uppercase()
}

/// Daten einer Code-Karte aus dem Eintrag. `labels` übersetzt Feldschlüssel und Textschlüssel (wie bei den
/// übrigen Sonderkarten), `foto` ist das Lichtbild als Daten-URI (Anhang „foto.jpg“).
pub fn daten(e: &Entry, t: &CardType, look: &Look, foto: Option<String>, labels: &dyn Fn(&str) -> String) -> Daten {
    let g = |k: &str| e.get(k).unwrap_or("").trim().to_string();
    let gestaltung = Gestaltung::von(&t.id, e.get("Code Design"));
    let mitglied = t.id == "membership";
    let farbe = farbe_von(&g("Brand Color")).unwrap_or(if mitglied { 0x1F4F8F } else { 0x1E7A5A });
    let einrichtung = [g("Issuer"), e.title.trim().to_string()].into_iter().find(|s| !s.is_empty()).unwrap_or_else(|| labels(if mitglied { "type_membership" } else { "type_customerCard" }));
    let titel = { let p = g("Product"); if p.is_empty() { labels(if mitglied { "codeTitleMember" } else { "type_customerCard" }) } else { p } };
    let nf = nummer_feld(&t.id);
    let mut nummer = g(nf);
    let code = g("Barcode Value");
    let format = { let f = g("Barcode Format"); if f.is_empty() { "qr".to_string() } else { f } };
    if nummer.is_empty() && format != "qr" { nummer = code.clone(); }
    let gueltig_feld = if !g("Expiry").is_empty() { "Expiry" } else { "Valid Until" };
    let since = g("Member Since");
    let jahr = since.rsplit(['.', '/', '-']).find(|s| s.len() == 4 && s.chars().all(|c| c.is_ascii_digit())).map(String::from).unwrap_or(since.clone());
    let fuss_links = [g("Department"), g("Status Level")].into_iter().find(|s| !s.is_empty()).unwrap_or_default();
    let fuss_rechts = if jahr.is_empty() { String::new() } else { format!("{} {jahr}", labels("field_memberSince")) };
    // Rückseite: alle übrigen sichtbaren Angaben in Reihenfolge des Typs, dann Zusatzfelder
    let vorne = ["Issuer", "Product", "Cardholder", nf, "Expiry", "Valid Until", "Barcode Value", "Barcode Format", "Code Design", "Brand Color",
                 "Department", "Notes", "Service Phone", "URL", "UserName"];
    let mut zeilen = vec![];
    let mut keys: Vec<String> = t.fields.iter().filter(|f| !f.protected).map(|f| f.key.clone()).collect();
    for f in crate::types::parse_extra_fields(e.values.get(crate::types::EXTRA_FIELDS_KEY).map(String::as_str)) {
        if !f.protected && !keys.contains(&f.key) { keys.push(f.key); }
    }
    let geschuetzt: Vec<String> = t.fields.iter().filter(|f| f.protected).map(|f| f.key.clone()).collect();
    let mut rest: Vec<&String> = e.values.keys().filter(|k| !keys.contains(k) && !geschuetzt.contains(k) && !crate::types::INTERNAL_KEYS.contains(&k.as_str())).collect();
    rest.sort();
    keys.extend(rest.into_iter().cloned());
    for k in keys {
        if vorne.contains(&k.as_str()) || (gestaltung == Gestaltung::Mitglied && (k == "Status Level" && fuss_links == g("Status Level"))) { continue; }
        let v = g(&k);
        if v.is_empty() || matches!(k.as_str(), "PIN" | "Password") { continue; }
        zeilen.push((labels(&k), v));
    }
    let hinweise: Vec<String> = { let n = g("Notes"); if n.is_empty() { labels(if mitglied { "codeBackHintMember" } else { "codeBackHint" }).lines().map(String::from).collect() } else { n.lines().map(String::from).collect() } };
    let service = { let s = g("Service Phone"); if s.is_empty() { String::new() } else { format!("{} {s}", labels("Service Phone")) } };
    Daten {
        gestaltung, farbe, logo: look.logo.clone(), foto, kuerzel: kuerzel(&einrichtung), einrichtung, titel,
        inhaber: g("Cardholder"), inhaber_etikett: labels("Cardholder"),
        nummer, nummer_etikett: labels(nf), gueltig: g(gueltig_feld), gueltig_etikett: labels("Expiry"),
        code, format, fuss_links, fuss_rechts, zeilen, hinweise, service,
        unterschrift: labels("codeSignature"), scan_hinweis: labels("codeScanAtTill"),
    }
}

// ---- Bausteine -------------------------------------------------------------------------------------

fn verlauf(d: &mut Doc, c: u32) -> String { d.gradient(&[lighter(c, 0.12), c, darker(c, 0.8)], 125.0) }
fn schrift(c: u32) -> &'static str { if lum(c) > 0.62 { DUNKEL } else { "#ffffff" } }
fn toenung(c: u32, f: f64) -> String { hex(lighter(c, f)) }

/// Schriftgröße so, dass `s` in `breite` passt (em = mittlere Zeichenbreite im Verhältnis zur Schriftgröße).
fn passend(s: &str, breite: f64, groesse: f64, em: f64) -> f64 { groesse.min(breite / (s.chars().count().max(1) as f64 * em)) }

fn esc(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }

/// Marke: echtes Logo (weißes Feld, Logo eingepasst) oder abgerundetes Quadrat mit Kürzel. Rückgabe: rechte Kante.
fn marke(d: &mut Doc, k: &Daten, x: f64, y: f64, s: f64, grund: &str, schrift: &str) -> f64 {
    if let Some(src) = &k.logo {
        let w = s * 2.6;
        d.rect(x, y, w, s, "#ffffff", &format!("rx=\"{:.2}\"", s * 0.24));
        let p = s * 0.14;
        let _ = write!(d.body, "<image x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" preserveAspectRatio=\"xMidYMid meet\" xlink:href=\"{}\"/>", x + p, y + p, w - 2.0 * p, s - 2.0 * p, esc(src));
        return x + w;
    }
    d.rect(x, y, s, s, grund, &format!("rx=\"{:.2}\"", s * 0.24));
    let g = passend(&k.kuerzel, s * 0.78, s * 0.44, 0.72);
    d.text(x + s / 2.0, y + s / 2.0 + g * 0.36, g, 800, schrift, &k.kuerzel, "text-anchor=\"middle\" letter-spacing=\"-0.05\"");
    x + s
}

/// Kleine Überschrift über einem Wert (Versalien, gesperrt).
fn etikett(d: &mut Doc, x: f64, y: f64, s: &str, farbe: &str, extra: &str) {
    d.text(x, y, 1.45, 700, farbe, &s.to_uppercase(), &format!("letter-spacing=\"0.22\" {extra}"));
}

/// QR-Code (Fehlerkorrektur M) auf weißem Feld; Ruhezone 4 Module (ISO/IEC 18004).
fn qr_feld(d: &mut Doc, x: f64, y: f64, kante: f64, daten: &str, rx: f64) -> bool {
    let Ok(code) = qrcode::QrCode::with_error_correction_level(daten.as_bytes(), qrcode::EcLevel::M) else { return false };
    let n = code.width();
    let m = kante / (n as f64 + 8.0);
    d.rect(x, y, kante, kante, "#ffffff", &format!("rx=\"{rx:.2}\""));
    let farben = code.to_colors();
    let mut p = String::new();
    for zeile in 0..n {
        let mut i = 0;
        while i < n {
            if farben[zeile * n + i] == qrcode::Color::Dark {
                let a = i;
                while i < n && farben[zeile * n + i] == qrcode::Color::Dark { i += 1; }
                let _ = write!(p, "M{:.3} {:.3}h{:.3}v{m:.3}h-{:.3}z", x + (4.0 + a as f64) * m, y + (4.0 + zeile as f64) * m, (i - a) as f64 * m, (i - a) as f64 * m);
            } else { i += 1; }
        }
    }
    let _ = write!(d.body, "<path d=\"{p}\" fill=\"#111111\" shape-rendering=\"crispEdges\"/>");
    true
}

/// Strichcode mittig in das Feld (x, y, w, h) ohne eigenen Grund; Ruhezonen nach Art, Klarschrift darunter
/// (EAN/UPC in der üblichen Aufteilung mit verlängerten Randzeichen). `m_max` = größte Modulbreite.
fn strichcode(d: &mut Doc, x: f64, y: f64, w: f64, h: f64, m_max: f64, format: &str, wert: &str, schrift: f64) -> bool {
    let Some(st) = crate::strichcode::strich(format, wert) else { return false };
    let bits = &st.module;
    let (rl, rr) = (st.ruhe_l, st.ruhe_r);
    let gesamt = (bits.len() + rl + rr) as f64;
    let m = (w / gesamt).min(m_max);
    let x0 = x + (w - gesamt * m) / 2.0 + rl as f64 * m;
    let balken = h - schrift * 1.3;
    let n = bits.len();
    let schutz = |i: usize| match st.format {
        "ean13" | "upca" => i < 3 || (45..50).contains(&i) || i >= 92 || (st.format == "upca" && (i < 10 || i >= 85)),
        "ean8" => i < 3 || (31..36).contains(&i) || i >= 64,
        _ => false,
    };
    let mut p = String::new();
    let mut i = 0;
    while i < n {
        if bits[i] {
            let a = i;
            while i < n && bits[i] { i += 1; }
            let hb = if schutz(a) { balken + schrift * 0.7 } else { balken };
            let _ = write!(p, "M{:.3} {y:.3}h{:.3}v{hb:.3}h-{:.3}z", x0 + a as f64 * m, (i - a) as f64 * m, (i - a) as f64 * m);
        } else { i += 1; }
    }
    let _ = write!(d.body, "<path d=\"{p}\" fill=\"#111111\" shape-rendering=\"crispEdges\"/>");
    let grund = y + balken + schrift * 1.08;
    let mono = "font-family=\"DejaVu Sans Mono\" text-anchor=\"middle\"";
    let z: Vec<String> = st.text.chars().map(|c| c.to_string()).collect();
    match st.format {
        "ean13" => {
            d.text(x0 - 5.5 * m, grund, schrift, 400, "#111111", &z[0], mono);
            for k in 0..6 {
                d.text(x0 + (6.5 + 7.0 * k as f64) * m, grund, schrift, 400, "#111111", &z[1 + k], mono);
                d.text(x0 + (53.5 + 7.0 * k as f64) * m, grund, schrift, 400, "#111111", &z[7 + k], mono);
            }
        }
        "ean8" => for k in 0..4 {
            d.text(x0 + (6.5 + 7.0 * k as f64) * m, grund, schrift, 400, "#111111", &z[k], mono);
            d.text(x0 + (39.5 + 7.0 * k as f64) * m, grund, schrift, 400, "#111111", &z[4 + k], mono);
        },
        "upca" => {
            let klein = schrift * 0.75;
            d.text(x0 - 5.0 * m, grund, klein, 400, "#111111", &z[0], mono);
            for k in 0..5 {
                d.text(x0 + (13.5 + 7.0 * k as f64) * m, grund, schrift, 400, "#111111", &z[1 + k], mono);
                d.text(x0 + (53.5 + 7.0 * k as f64) * m, grund, schrift, 400, "#111111", &z[6 + k], mono);
            }
            d.text(x0 + (n as f64 + 5.0) * m, grund, klein, 400, "#111111", &z[11], mono);
        }
        _ => {
            let s = passend(&st.text, n as f64 * m, schrift, 0.62);
            d.text(x0 + n as f64 * m / 2.0, grund, s, 400, "#111111", &st.text, &format!("{mono} letter-spacing=\"{:.2}\"", s * 0.12));
        }
    }
    true
}

/// Platzhalter in der diskreten Kachel: Code verborgen, nur eine blasse Andeutung (QR-Ecken bzw. Striche).
fn code_verborgen(d: &mut Doc, x: f64, y: f64, w: f64, h: f64, qr: bool, rx: f64) {
    d.rect(x, y, w, h, "#ffffff", &format!("rx=\"{rx:.2}\" opacity=\"0.55\""));
    let farbe = "#a7b0b8";
    if qr {
        let k0 = w.min(h);
        let s = k0 * 0.2;
        let (x0, y0, k) = (x + (w - k0) / 2.0 + k0 * 0.16, y + (h - k0) / 2.0 + k0 * 0.16, k0 * 0.68);
        for (dx, dy) in [(0.0, 0.0), (k - s, 0.0), (0.0, k - s)] {
            let _ = write!(d.body, "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"{s:.2}\" height=\"{s:.2}\" rx=\"{:.2}\" fill=\"none\" stroke=\"{farbe}\" stroke-width=\"{:.2}\"/>", x0 + dx, y0 + dy, s * 0.18, s * 0.16);
            let _ = write!(d.body, "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" rx=\"{:.2}\" fill=\"{farbe}\"/>", x0 + dx + s * 0.3, y0 + dy + s * 0.3, s * 0.4, s * 0.4, s * 0.08);
        }
    } else {
        // gleichmäßige, unlesbare Andeutung (keine Module eines echten Codes)
        let mut p = String::new();
        let (n, bx) = (34, w * 0.7 / 34.0);
        for i in 0..n {
            let b = [1.0, 0.5, 2.0, 0.5, 1.5, 1.0, 0.5][i % 7] * bx * 0.45;
            let _ = write!(p, "M{:.2} {:.2}h{b:.2}v{:.2}h-{b:.2}z", x + w * 0.15 + i as f64 * bx, y + h * 0.22, h * 0.5);
        }
        let _ = write!(d.body, "<path d=\"{p}\" fill=\"{farbe}\"/>");
    }
}

/// Nummer für die Kachel: nur die letzten drei Zeichen.
pub fn verdeckt(nummer: &str) -> String {
    let z: Vec<char> = nummer.chars().filter(|c| !c.is_whitespace()).collect();
    if z.is_empty() { return String::new(); }
    let rest: String = z[z.len().saturating_sub(3)..].iter().collect();
    format!("•••• {rest}")
}

fn ist_qr(k: &Daten) -> bool { k.format == "qr" }
fn hat_code(k: &Daten) -> bool { !k.code.is_empty() && k.format != "none" }

/// Ohne zeichenbaren Code: Nummer groß in das weiße Feld (z. B. falsche EAN-Prüfziffer oder Art ohne Zeichner).
fn ersatz(d: &mut Doc, x: f64, y: f64, w: f64, h: f64, text: &str) {
    d.rect(x, y, w, h, "#ffffff", "rx=\"1.6\"");
    let s = passend(text, w - 6.0, 4.0, 0.62);
    d.text(x + w / 2.0, y + h / 2.0 + s * 0.35, s, 400, DUNKEL, text, "font-family=\"DejaVu Sans Mono\" text-anchor=\"middle\"");
}

fn fertig(d: Doc) -> String {
    let (w, h) = (d.w, d.h);
    format!("<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\"><defs><clipPath id=\"c\"><rect width=\"{w}\" height=\"{h}\" rx=\"3.18\"/></clipPath>{}</defs><g clip-path=\"url(#c)\">{}</g></svg>",
        d.defs, d.body)
}

// ---- Gestaltungen ------------------------------------------------------------------------------------

fn kundenkarte(k: &Daten, diskret: bool) -> String {
    let mut d = Doc::new(CARD_W, CARD_H);
    let (w, h) = (CARD_W, CARD_H);
    let ink = schrift(k.farbe);
    let grund = toenung(k.farbe, 0.93);
    d.rect(0.0, 0.0, w, h, &grund, "");
    let v = verlauf(&mut d, k.farbe);
    d.rect(0.0, 0.0, w, 15.0, &v, "");
    let r = marke(&mut d, k, 4.8, 3.4, 8.2, "#ffffff", &hex(k.farbe));
    d.text(r + 2.6, 8.4, passend(&k.einrichtung, w - r - 8.0, 4.1, 0.62), 800, ink, &k.einrichtung, "letter-spacing=\"-0.05\"");
    d.text(r + 2.6, 11.9, 1.9, 600, ink, &k.titel, "opacity=\"0.85\" letter-spacing=\"0.1\"");
    let nummer = if diskret { verdeckt(&k.nummer) } else { k.nummer.clone() };
    let inhaber = k.inhaber.to_uppercase();
    if ist_qr(k) && hat_code(k) {
        let (qx, qy, qs) = (w - 4.6 - 31.0, 18.4, 31.0);
        if diskret { code_verborgen(&mut d, qx, qy, qs, qs, true, 1.6); } else if !qr_feld(&mut d, qx, qy, qs, &k.code, 1.6) { ersatz(&mut d, qx, qy, qs, qs, "QR"); }
        let mut y = 23.0;
        if !inhaber.is_empty() {
            etikett(&mut d, 5.0, y, &k.inhaber_etikett, GRAU, "");
            d.text(5.0, y + 4.2, passend(&inhaber, 42.0, 2.8, 0.7), 800, DUNKEL, &inhaber, "letter-spacing=\"0.15\"");
            y += 10.4;
        }
        if !nummer.is_empty() {
            etikett(&mut d, 5.0, y, &k.nummer_etikett, GRAU, "");
            d.text(5.0, y + 4.4, passend(&nummer, 42.0, 3.0, 0.66), 400, DUNKEL, &nummer, "font-family=\"DejaVu Sans Mono\" letter-spacing=\"0.2\"");
            y += 10.4;
        }
        if !k.gueltig.is_empty() {
            etikett(&mut d, 5.0, y, &k.gueltig_etikett, GRAU, "");
            d.text(5.0, y + 4.2, 2.8, 700, DUNKEL, &k.gueltig, "");
        }
    } else {
        let (fx, fy, fw, fh) = (4.6, 18.0, w - 9.2, 23.4);
        if diskret || !hat_code(k) {
            if diskret { code_verborgen(&mut d, fx, fy, fw, fh, false, 1.6); } else { ersatz(&mut d, fx, fy, fw, fh, &k.nummer); }
        } else {
            d.rect(fx, fy, fw, fh, "#ffffff", "rx=\"1.6\"");
            if !strichcode(&mut d, fx, fy + 1.6, fw, fh - 2.6, 0.55, &k.format, &k.code, 2.9) { ersatz(&mut d, fx, fy, fw, fh, &k.code); }
        }
        if !inhaber.is_empty() {
            etikett(&mut d, 5.0, 45.6, &k.inhaber_etikett, GRAU, "");
            d.text(5.0, 49.8, passend(&inhaber, 40.0, 2.7, 0.7), 800, DUNKEL, &inhaber, "letter-spacing=\"0.15\"");
        }
        if !nummer.is_empty() {
            etikett(&mut d, w - 5.0, 45.6, &k.nummer_etikett, GRAU, "text-anchor=\"end\"");
            d.text(w - 5.0, 49.8, passend(&nummer, 34.0, 2.7, 0.66), 400, DUNKEL, &nummer, "font-family=\"DejaVu Sans Mono\" text-anchor=\"end\" letter-spacing=\"0.2\"");
        }
    }
    fertig(d)
}

/// Rückseite der Kunden- und Strichcode-Karte: Hausfarbe, Nummer, Unterschriftsfeld, Hinweise, Servicenummer.
fn kundenkarte_hinten(k: &Daten, diskret: bool) -> String {
    let mut d = Doc::new(CARD_W, CARD_H);
    let (w, h) = (CARD_W, CARD_H);
    let ink = schrift(k.farbe);
    let v = verlauf(&mut d, k.farbe);
    d.rect(0.0, 0.0, w, h, &v, "");
    let r = marke(&mut d, k, 4.8, 4.2, 5.6, "#ffffff", &hex(k.farbe));
    d.text(r + 2.0, 8.6, passend(&k.einrichtung, 40.0, 2.8, 0.62), 800, ink, &k.einrichtung, "");
    if !k.nummer.is_empty() {
        etikett(&mut d, w - 5.0, 6.2, &k.nummer_etikett, ink, "text-anchor=\"end\" opacity=\"0.8\"");
        let n = if diskret { verdeckt(&k.nummer) } else { k.nummer.clone() };
        d.text(w - 5.0, 9.8, passend(&n, 30.0, 2.6, 0.62), 400, ink, &n, "font-family=\"DejaVu Sans Mono\" text-anchor=\"end\"");
    }
    d.rect(4.8, 15.0, 50.0, 8.6, "#ffffff", "rx=\"0.8\"");
    d.text(5.6, 26.2, 1.5, 600, ink, &k.unterschrift, "opacity=\"0.8\"");
    let mut y = 31.4;
    for (l, wert) in k.zeilen.iter().take(2) {
        let t = format!("{l}: {}", if diskret { "••••••" } else { wert });
        d.text(5.0, y, passend(&t, w - 10.0, 2.0, 0.55), 700, ink, &t, "");
        y += 3.4;
    }
    for z in k.hinweise.iter().take(if k.zeilen.is_empty() { 4 } else { 3 }) {
        d.text(5.0, y + 0.6, passend(z, w - 10.0, 2.1, 0.52), 600, ink, z, "");
        y += 3.5;
    }
    d.text(5.0, h - 4.6, passend(&k.service, w - 10.0, 1.8, 0.52), 600, ink, &k.service, "opacity=\"0.85\"");
    fertig(d)
}

fn ausweis(k: &Daten, diskret: bool) -> String {
    let mut d = Doc::new(CARD_W, CARD_H);
    let (w, h) = (CARD_W, CARD_H);
    let ink = schrift(k.farbe);
    d.rect(0.0, 0.0, w, h, "#fbfbfa", "");
    let v = verlauf(&mut d, k.farbe);
    d.rect(0.0, 0.0, w, 12.6, &v, "");
    let r = marke(&mut d, k, 4.6, 2.4, 7.8, "#ffffff", &hex(k.farbe));
    d.text(r + 2.2, 6.9, passend(&k.einrichtung, w - r - 7.0, 3.3, 0.6), 800, ink, &k.einrichtung, "letter-spacing=\"-0.03\"");
    d.text(r + 2.2, 10.3, 1.7, 700, ink, &k.titel.to_uppercase(), "letter-spacing=\"0.4\" opacity=\"0.85\"");
    // Fußband in zarter Tönung
    d.rect(0.0, h - 7.4, w, 7.4, &toenung(k.farbe, 0.86), "");
    let fuss = hex(darker(k.farbe, 0.7));
    d.text(5.0, h - 2.9, 2.1, 700, &fuss, &k.fuss_links, "");
    d.text(w - 5.0, h - 2.9, 2.1, 600, &fuss, &k.fuss_rechts, "text-anchor=\"end\"");
    d.photo(5.0, 15.6, 19.0, 24.4, k.foto.as_deref());
    let (vor, nach) = k.inhaber.trim().rsplit_once(' ').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or((String::new(), k.inhaber.trim().to_string()));
    let x = 27.0;
    let rechts = if hat_code(k) { w - 4.6 - 26.0 - 1.6 } else { w - 5.0 };
    if !k.inhaber.trim().is_empty() {
        etikett(&mut d, x, 18.0, &k.inhaber_etikett, GRAU, "");
        d.text(x, 21.8, passend(&vor, rechts - x, 2.6, 0.6), 600, DUNKEL, &vor, "");
        let n = nach.to_uppercase();
        d.text(x, 25.4, passend(&n, rechts - x, 3.0, 0.72), 800, DUNKEL, &n, "letter-spacing=\"0.1\"");
    }
    let nummer = if diskret { verdeckt(&k.nummer) } else { k.nummer.clone() };
    if !nummer.is_empty() {
        etikett(&mut d, x, 30.6, &k.nummer_etikett, GRAU, "");
        d.text(x, 34.4, passend(&nummer, rechts - x, 2.7, 0.62), 400, DUNKEL, &nummer, "font-family=\"DejaVu Sans Mono\"");
    }
    if !k.gueltig.is_empty() {
        etikett(&mut d, x, 38.8, &k.gueltig_etikett, GRAU, "");
        d.text(x, 42.6, 2.7, 700, DUNKEL, &k.gueltig, "");
    }
    if hat_code(k) {
        let (qx, qy, qs) = (w - 4.6 - 26.0, 15.2, 26.0);
        if diskret { code_verborgen(&mut d, qx, qy, qs, qs, ist_qr(k), 1.2); }
        else if ist_qr(k) {
            // feiner Rahmen, damit das weiße Feld auf dem hellen Grund sichtbar bleibt
            d.rect(qx - 0.25, qy - 0.25, qs + 0.5, qs + 0.5, "#e1e4e7", "rx=\"1.4\"");
            if !qr_feld(&mut d, qx, qy, qs, &k.code, 1.2) { ersatz(&mut d, qx, qy, qs, qs, "QR"); }
        } else {
            // Strichcode im Codefeld (Mitgliedsausweis mit Strichcode)
            d.rect(qx - 0.25, qy - 0.25, qs + 0.5, qs + 0.5, "#e1e4e7", "rx=\"1.4\"");
            d.rect(qx, qy, qs, qs, "#ffffff", "rx=\"1.2\"");
            if !strichcode(&mut d, qx, qy + qs * 0.2, qs, qs * 0.6, 0.4, &k.format, &k.code, 2.0) { ersatz(&mut d, qx, qy, qs, qs, &k.code); }
        }
    }
    fertig(d)
}

/// Rückseite des Mitgliedsausweises: weitere Angaben, Hinweise, Unterschriftsfeld, Marke.
fn ausweis_hinten(k: &Daten, diskret: bool) -> String {
    let mut d = Doc::new(CARD_W, CARD_H);
    let (w, h) = (CARD_W, CARD_H);
    d.rect(0.0, 0.0, w, h, "#fbfbfa", "");
    let v = verlauf(&mut d, k.farbe);
    d.rect(0.0, 0.0, w, 3.2, &v, "");
    let mut y0 = 9.6;
    for (i, (l, wert)) in k.zeilen.iter().take(6).enumerate() {
        let x = 5.0 + (i % 3) as f64 * 26.5;
        let y = y0 + (i / 3) as f64 * 8.4;
        etikett(&mut d, x, y, l, GRAU, "");
        let t = if diskret { "••••••".to_string() } else { wert.clone() };
        d.text(x, y + 4.0, passend(&t, 25.0, 2.6, 0.6), 700, DUNKEL, &t, "");
    }
    if !k.zeilen.is_empty() { y0 += if k.zeilen.len() > 3 { 19.4 } else { 11.4 }; } else { y0 = 10.0; }
    for (i, t) in k.hinweise.iter().take(4).enumerate() {
        let y = y0 + i as f64 * 3.3;
        if y > 33.0 { break; }
        d.text(5.0, y, passend(t, w - 10.0, 2.0, 0.5), 500, DUNKEL, t, "");
    }
    d.rect(5.0, 35.4, 46.0, 9.0, "#ffffff", "rx=\"0.8\" stroke=\"#cfd5da\" stroke-width=\"0.25\"");
    d.text(5.4, 47.4, 1.5, 600, GRAU, &k.unterschrift, "");
    d.text(5.0, h - 2.4, passend(&k.service, 60.0, 1.6, 0.52), 600, GRAU, &k.service, "");
    let s = 9.0;
    let breite = if k.logo.is_some() { s * 2.6 } else { s };
    marke(&mut d, k, w - 4.8 - breite, h - 4.6 - s, s, &hex(k.farbe), schrift(k.farbe));
    fertig(d)
}

fn app_code(k: &Daten, diskret: bool) -> String {
    let (w, h) = (CARD_H, CARD_W);
    let mut d = Doc::new(w, h);
    let ink = schrift(k.farbe);
    d.rect(0.0, 0.0, w, h, "#ffffff", "");
    let v = verlauf(&mut d, k.farbe);
    d.rect(0.0, 0.0, w, 9.4, &v, "");
    let r = marke(&mut d, k, 4.4, 1.9, 5.6, "#ffffff", &hex(k.farbe));
    d.text(r + 2.0, 6.2, passend(&k.einrichtung, w - r - 6.0, 3.1, 0.62), 800, ink, &k.einrichtung, "");
    d.text(w / 2.0, 15.0, 1.9, 600, GRAU, &k.titel.to_uppercase(), "text-anchor=\"middle\" letter-spacing=\"0.3\"");
    let qs = 43.0;
    let (qx, qy) = ((w - qs) / 2.0, 17.6);
    if hat_code(k) {
        if diskret { code_verborgen(&mut d, qx + 4.0, qy + 4.0, qs - 8.0, qs - 8.0, ist_qr(k), 1.2); }
        else if ist_qr(k) { if !qr_feld(&mut d, qx, qy, qs, &k.code, 1.2) { ersatz(&mut d, qx, qy, qs, qs, "QR"); } }
        else if !strichcode(&mut d, 1.0, qy + 8.0, w - 2.0, 26.0, 0.5, &k.format, &k.code, 2.6) { ersatz(&mut d, qx, qy, qs, qs, &k.code); }
    }
    d.text(w / 2.0, 66.4, passend(&k.inhaber, 44.0, 3.3, 0.6), 800, DUNKEL, &k.inhaber, "text-anchor=\"middle\"");
    let nummer = if diskret { verdeckt(&k.nummer) } else { k.nummer.clone() };
    d.text(w / 2.0, 71.4, passend(&nummer, 46.0, 3.0, 0.66), 400, "#2f3a44", &nummer, "font-family=\"DejaVu Sans Mono\" text-anchor=\"middle\" letter-spacing=\"0.25\"");
    d.text(w / 2.0, 77.0, 1.8, 500, GRAU, &k.scan_hinweis, "text-anchor=\"middle\"");
    d.rect(0.0, h - 2.6, w, 2.6, &hex(k.farbe), "");
    fertig(d)
}

/// Rückseite der App-Code-Karte (hochkant): Band, weitere Angaben, Hinweise.
fn app_code_hinten(k: &Daten, diskret: bool) -> String {
    let (w, h) = (CARD_H, CARD_W);
    let mut d = Doc::new(w, h);
    d.rect(0.0, 0.0, w, h, "#ffffff", "");
    let v = verlauf(&mut d, k.farbe);
    d.rect(0.0, 0.0, w, 9.4, &v, "");
    let ink = schrift(k.farbe);
    let r = marke(&mut d, k, 4.4, 1.9, 5.6, "#ffffff", &hex(k.farbe));
    d.text(r + 2.0, 6.2, passend(&k.einrichtung, w - r - 6.0, 3.1, 0.62), 800, ink, &k.einrichtung, "");
    let mut y = 17.0;
    for (l, wert) in k.zeilen.iter().take(5) {
        etikett(&mut d, 5.0, y, l, GRAU, "");
        let t = if diskret { "••••••".to_string() } else { wert.clone() };
        d.text(5.0, y + 4.0, passend(&t, w - 10.0, 2.7, 0.6), 700, DUNKEL, &t, "");
        y += 9.0;
    }
    for t in k.hinweise.iter().take(5) {
        if y > 74.0 { break; }
        d.text(5.0, y + 1.0, passend(t, w - 10.0, 2.0, 0.5), 500, DUNKEL, t, "");
        y += 3.4;
    }
    d.text(5.0, h - 5.4, passend(&k.service, w - 10.0, 1.7, 0.52), 600, GRAU, &k.service, "");
    d.rect(0.0, h - 2.6, w, 2.6, &hex(k.farbe), "");
    fertig(d)
}

fn strichcode_karte(k: &Daten, diskret: bool) -> String {
    let mut d = Doc::new(CARD_W, CARD_H);
    let (w, h) = (CARD_W, CARD_H);
    let ink = schrift(k.farbe);
    d.rect(0.0, 0.0, w, h, "#ffffff", "");
    let v = verlauf(&mut d, k.farbe);
    d.rect(0.0, 0.0, w, 9.0, &v, "");
    let r = marke(&mut d, k, 4.4, 1.8, 5.4, "#ffffff", &hex(k.farbe));
    let inhaber = k.inhaber.to_uppercase();
    let platz_name = if inhaber.is_empty() { w - r - 7.0 } else { (w - r - 10.0) * 0.6 };
    d.text(r + 2.0, 6.1, passend(&k.einrichtung, platz_name, 2.9, 0.62), 800, ink, &k.einrichtung, "");
    d.text(w - 4.8, 6.0, passend(&inhaber, 26.0, 2.0, 0.7), 700, ink, &inhaber, "text-anchor=\"end\" letter-spacing=\"0.15\" opacity=\"0.92\"");
    if diskret || !hat_code(k) {
        if diskret { code_verborgen(&mut d, 4.0, 13.0, w - 8.0, 26.0, ist_qr(k), 1.2); }
        let n = if diskret { verdeckt(&k.nummer) } else { k.nummer.clone() };
        d.text(w / 2.0, 47.0, passend(&n, w - 10.0, 3.4, 0.62), 400, DUNKEL, &n, "font-family=\"DejaVu Sans Mono\" text-anchor=\"middle\"");
    } else if ist_qr(k) {
        // QR auf der Strichcode-Karte: groß in der Mitte, Nummer rechts daneben
        if !qr_feld(&mut d, 4.0, 11.0, 40.0, &k.code, 1.0) { ersatz(&mut d, 4.0, 11.0, 40.0, 40.0, "QR"); }
        etikett(&mut d, 48.0, 26.0, &k.nummer_etikett, GRAU, "");
        d.text(48.0, 30.6, passend(&k.nummer, w - 52.0, 3.0, 0.62), 400, DUNKEL, &k.nummer, "font-family=\"DejaVu Sans Mono\"");
    } else if !strichcode(&mut d, 2.6, 13.2, w - 5.2, 36.4, 0.62, &k.format, &k.code, 3.5) {
        ersatz(&mut d, 4.0, 13.0, w - 8.0, 34.0, &k.code);
    }
    fertig(d)
}

/// SVG einer Code-Karte (Vorderseite bzw. Rückseite; `diskret` = Kachel mit gekürzter Nummer, ohne lesbaren Code).
pub fn svg(k: &Daten, back: bool, diskret: bool) -> String {
    match (k.gestaltung, back) {
        (Gestaltung::Kunde, false) => kundenkarte(k, diskret),
        (Gestaltung::Mitglied, false) => ausweis(k, diskret),
        (Gestaltung::App, false) => app_code(k, diskret),
        (Gestaltung::Strich, false) => strichcode_karte(k, diskret),
        (Gestaltung::Mitglied, true) => ausweis_hinten(k, diskret),
        (Gestaltung::App, true) => app_code_hinten(k, diskret),
        (_, true) => kundenkarte_hinten(k, diskret),
    }
}

// ---- Code abspielen ---------------------------------------------------------------------------------

/// Kann der Code einer Karte gezeigt werden (Inhalt vorhanden, Art zeichenbar, Prüfziffer stimmt)?
pub fn abspielbar(format: &str, wert: &str) -> bool {
    let wert = wert.trim();
    if wert.is_empty() { return false; }
    match format {
        "" | "qr" => qrcode::QrCode::with_error_correction_level(wert.as_bytes(), qrcode::EcLevel::M).is_ok(),
        f => crate::strichcode::strich(f, wert).is_some(),
    }
}

/// Code zum Vorzeigen an der Kasse als SVG in Bildpunkten (`w` × `h`, weißer Grund): so groß wie möglich,
/// Module auf ganze Bildpunkte gerundet (scharfe Kanten für den Scanner), Ruhezonen eingehalten,
/// bei Strichcodes Klarschrift darunter. Rückgabe: SVG und tatsächliche Höhe (Strichcodes sind flacher).
pub fn abspiel_svg(format: &str, wert: &str, w: u32, h: u32) -> Option<(String, u32)> {
    let wert = wert.trim();
    let (wf, hf) = (w as f64, h as f64);
    if format.is_empty() || format == "qr" {
        let code = qrcode::QrCode::with_error_correction_level(wert.as_bytes(), qrcode::EcLevel::M).ok()?;
        let n = code.width();
        let kante = w.min(h);
        let m = (kante as usize / (n + 8)).max(1) as f64;
        let s = m * (n + 8) as f64;
        let mut p = String::new();
        for (i, c) in code.to_colors().iter().enumerate() {
            if *c == qrcode::Color::Dark { let _ = write!(p, "M{} {}h{m}v{m}h-{m}z", (4 + i % n) as f64 * m, (4 + i / n) as f64 * m); }
        }
        let k = kante;
        let o = ((k as f64 - s) / 2.0).floor();
        return Some((format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{k}\" height=\"{k}\" viewBox=\"0 0 {k} {k}\" shape-rendering=\"crispEdges\"><rect width=\"{k}\" height=\"{k}\" fill=\"#fff\"/><path transform=\"translate({o} {o})\" d=\"{p}\" fill=\"#000\"/></svg>"), k));
    }
    let st = crate::strichcode::strich(format, wert)?;
    let gesamt = st.module.len() + st.ruhe_l + st.ruhe_r;
    let m = (w as usize / gesamt).max(1) as f64;
    let breite = m * gesamt as f64;
    // Höhe: mindestens 15 % der Breite (EAN-Vorgabe), höchstens die halbe Breite
    let hoch = (breite * 0.5).min(hf).max(breite * 0.15).round();
    let schrift = (m * 9.0).clamp(10.0, hoch * 0.16);
    let ox = ((wf - breite) / 2.0).floor();
    let mut d = Doc::new(wf, hoch);
    d.rect(0.0, 0.0, wf, hoch, "#ffffff", "");
    strichcode(&mut d, ox, schrift * 0.4, breite, hoch - schrift * 0.6, m, st.format, wert, schrift);
    let svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{w}\" height=\"{hoch}\" viewBox=\"0 0 {w} {hoch}\">{}</svg>", d.body);
    Some((svg, hoch as u32))
}

// Tests (Rundlauf Kartenbild → Decoder) stehen in code_lesen.rs, weil der Leser (WebAssembly) keinen Decoder hat.
