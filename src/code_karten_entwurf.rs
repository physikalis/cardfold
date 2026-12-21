//! Entwürfe für Karten mit QR- oder Strichcode: Kundenkarte, Mitgliedsausweis mit Foto, App-Code-Karte,
//! Strichcode-Karte und die Handyansicht „Code abspielen“. Nur Vorschaubilder zur Freigabe, noch nicht in der App.
//! Gezeichnet mit denselben Bausteinen wie die Sonderkarten (Doc, Manrope, DejaVu Sans Mono, Kartenmaß
//! 85,6 × 53,98 mm, Ecken 3,18 mm) und mit demselben Renderer (`card::rasterize`).
//! Jeder QR-Code im fertigen Bild wird mit rqrr wieder gelesen, jeder Strichcode aus einer Pixelzeile dekodiert.
//!
//! Von Hand: CARDFOLD_CODE_PNG=<Ordner> cargo test code_karten_vorschau -- --ignored --nocapture

use super::*;
use std::fmt::Write as _;

const DUNKEL: &str = "#1b1f23";
const GRAU: &str = "#5f6b76";
/// Auflösung der Kartenbilder (Pixel je Millimeter); Querformat = 1198 px breit.
const PX_MM: f64 = 14.0;

// ---- Bausteine ---------------------------------------------------------------------------------------

/// Hausfarbe einer Einrichtung (frei wählbar); Verlauf, Tönung und Schriftfarbe werden daraus abgeleitet.
#[derive(Clone, Copy)]
struct Farbe(u32);

impl Farbe {
    fn verlauf(self, d: &mut Doc) -> String { d.gradient(&[lighter(self.0, 0.12), self.0, darker(self.0, 0.8)], 125.0) }
    fn schrift(self) -> &'static str { if lum(self.0) > 0.62 { DUNKEL } else { "#ffffff" } }
    fn toenung(self, f: f64) -> String { hex(lighter(self.0, f)) }
    fn hex(self) -> String { hex(self.0) }
}

/// Was eine Karte zeigt (nur Musterdaten).
#[derive(Clone)]
struct Karte<'a> {
    farbe: Farbe,
    einrichtung: &'a str,
    kuerzel: &'a str,
    titel: &'a str,
    inhaber: &'a str,
    nummer: &'a str,
    /// Inhalt des Codes und Format („qr“, „ean13“, „code128“).
    code: &'a str,
    format: &'static str,
}

/// Lage eines gezeichneten Strichcodes (für die Leseprüfung im fertigen Bild).
struct Lage { y_mitte: f64, x_links: f64, x_rechts: f64, module: usize, ruhe_l: usize, ruhe_r: usize, format: &'static str, wert: String }

/// Fertige Zeichnung mit allem, was im Bild wieder lesbar sein muss.
struct Bild { svg: String, einheit_px: f64, qr: Vec<String>, striche: Vec<Lage> }

struct Zeichnung { d: Doc, qr: Vec<String>, striche: Vec<Lage> }

impl Zeichnung {
    fn karte(hoch: bool) -> Self {
        let (w, h) = if hoch { (CARD_H, CARD_W) } else { (CARD_W, CARD_H) };
        Zeichnung { d: Doc::new(w, h), qr: vec![], striche: vec![] }
    }
    /// SVG mit Kartenecken (3,18 mm, auch hochkant) bzw. ohne Ecken (r = 0, Handyansicht).
    fn fertig(self, r: f64, einheit_px: f64) -> Bild {
        let Zeichnung { d, qr, striche } = self;
        let svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\"><defs><clipPath id=\"c\"><rect width=\"{w}\" height=\"{h}\" rx=\"{r:.2}\"/></clipPath>{}</defs><g clip-path=\"url(#c)\">{}</g></svg>",
            d.defs, d.body, w = d.w, h = d.h);
        Bild { svg, einheit_px, qr, striche }
    }
}

/// Schriftgröße so, dass `s` in `breite` passt (em = mittlere Zeichenbreite im Verhältnis zur Schriftgröße).
fn passend(s: &str, breite: f64, groesse: f64, em: f64) -> f64 {
    groesse.min(breite / (s.chars().count().max(1) as f64 * em))
}

/// Neutrale Platzhaltermarke für das Logo: abgerundetes Quadrat mit Kürzel (echtes Logo kommt später aus dem Logo-Ordner).
fn marke(d: &mut Doc, x: f64, y: f64, s: f64, kuerzel: &str, grund: &str, schrift: &str) {
    d.rect(x, y, s, s, grund, &format!("rx=\"{:.2}\"", s * 0.24));
    let g = passend(kuerzel, s * 0.78, s * 0.44, 0.72);
    d.text(x + s / 2.0, y + s / 2.0 + g * 0.36, g, 800, schrift, kuerzel, "text-anchor=\"middle\" letter-spacing=\"-0.05\"");
}

/// Kleine Überschrift über einem Wert (Versalien, gesperrt).
fn etikett(d: &mut Doc, x: f64, y: f64, s: &str, farbe: &str, extra: &str) {
    d.text(x, y, 1.45, 700, farbe, s, &format!("letter-spacing=\"0.22\" {extra}"));
}

/// QR-Code (Fehlerkorrektur M) auf weißem Feld; Ruhezone 4 Module wie in ISO/IEC 18004 gefordert.
fn qr_feld(z: &mut Zeichnung, x: f64, y: f64, kante: f64, daten: &str, rx: f64) {
    let code = qrcode::QrCode::with_error_correction_level(daten.as_bytes(), qrcode::EcLevel::M).expect("QR-Code");
    let n = code.width();
    let m = kante / (n as f64 + 8.0);
    z.d.rect(x, y, kante, kante, "#ffffff", &format!("rx=\"{rx:.2}\""));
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
    let _ = write!(z.d.body, "<path d=\"{p}\" fill=\"#111111\" shape-rendering=\"crispEdges\"/>");
    z.qr.push(daten.to_string());
}

/// Strichcode (EAN-13 oder Code 128) mittig in das Feld (x, y, w, h) ohne eigenen Grund. Ruhezonen: EAN-13
/// links 11, rechts 7 Module; Code 128 je 10 Module. Klarschrift darunter, bei EAN-13 in der üblichen Aufteilung.
fn strichcode(z: &mut Zeichnung, x: f64, y: f64, w: f64, h: f64, m_max: f64, format: &'static str, wert: &str, schrift: f64) {
    let (bits, text, rl, rr) = match format {
        "ean13" => { let (b, t) = crate::strichcode::ean13(wert).expect("EAN-13"); (b, t, 11, 7) }
        _ => (crate::strichcode::code128(wert).expect("Code 128"), wert.to_string(), 10, 10),
    };
    let ean = format == "ean13";
    let gesamt = (bits.len() + rl + rr) as f64;
    let m = (w / gesamt).min(m_max);
    let x0 = x + (w - gesamt * m) / 2.0 + rl as f64 * m;
    let balken = h - schrift * 1.3;
    let schutz = |i: usize| ean && (i < 3 || (45..50).contains(&i) || i >= 92);
    let mut p = String::new();
    let mut i = 0;
    while i < bits.len() {
        if bits[i] {
            let a = i;
            while i < bits.len() && bits[i] { i += 1; }
            let hb = if schutz(a) { balken + schrift * 0.7 } else { balken };
            let _ = write!(p, "M{:.3} {y:.3}h{:.3}v{hb:.3}h-{:.3}z", x0 + a as f64 * m, (i - a) as f64 * m, (i - a) as f64 * m);
        } else { i += 1; }
    }
    let _ = write!(z.d.body, "<path d=\"{p}\" fill=\"#111111\" shape-rendering=\"crispEdges\"/>");
    let grund = y + balken + schrift * 1.08;
    let mono = "font-family=\"DejaVu Sans Mono\" text-anchor=\"middle\"";
    if ean {
        let ziffern: Vec<String> = text.chars().map(|c| c.to_string()).collect();
        z.d.text(x0 - 5.5 * m, grund, schrift, 400, "#111111", &ziffern[0], mono);
        for k in 0..6 {
            z.d.text(x0 + (6.5 + 7.0 * k as f64) * m, grund, schrift, 400, "#111111", &ziffern[1 + k], mono);
            z.d.text(x0 + (53.5 + 7.0 * k as f64) * m, grund, schrift, 400, "#111111", &ziffern[7 + k], mono);
        }
    } else {
        z.d.text(x0 + bits.len() as f64 * m / 2.0, grund, schrift, 400, "#111111", &text, &format!("{mono} letter-spacing=\"{:.2}\"", schrift * 0.12));
    }
    z.striche.push(Lage { y_mitte: y + balken / 2.0, x_links: x0, x_rechts: x0 + bits.len() as f64 * m, module: bits.len(), ruhe_l: rl, ruhe_r: rr, format, wert: text });
}

/// Platzhalter in der diskreten Kachel: Code ist verborgen, nur eine blasse Andeutung (QR-Ecken bzw. Striche).
fn code_verborgen(d: &mut Doc, x: f64, y: f64, w: f64, h: f64, qr: bool, rx: f64) {
    d.rect(x, y, w, h, "#ffffff", &format!("rx=\"{rx:.2}\" opacity=\"0.55\""));
    let farbe = "#a7b0b8";
    if qr {
        let s = w.min(h) * 0.2;
        let (x0, y0, k) = (x + (w - w.min(h)) / 2.0 + w.min(h) * 0.16, y + (h - w.min(h)) / 2.0 + w.min(h) * 0.16, w.min(h) * 0.68);
        for (dx, dy) in [(0.0, 0.0), (k - s, 0.0), (0.0, k - s)] {
            let _ = write!(d.body, "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"{s:.2}\" height=\"{s:.2}\" rx=\"{:.2}\" fill=\"none\" stroke=\"{farbe}\" stroke-width=\"{:.2}\"/>", x0 + dx, y0 + dy, s * 0.18, s * 0.16);
            let _ = write!(d.body, "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" rx=\"{:.2}\" fill=\"{farbe}\"/>", x0 + dx + s * 0.3, y0 + dy + s * 0.3, s * 0.4, s * 0.4, s * 0.08);
        }
    } else {
        let mut p = String::new();
        let (n, bx) = (34, w * 0.7 / 34.0);
        for i in 0..n {
            let b = [1.0, 0.5, 2.0, 0.5, 1.5, 1.0, 0.5][i % 7] * bx * 0.45;
            let _ = write!(p, "M{:.2} {:.2}h{b:.2}v{:.2}h-{b:.2}z", x + w * 0.15 + i as f64 * bx, y + h * 0.22, h * 0.5);
        }
        let _ = write!(d.body, "<path d=\"{p}\" fill=\"{farbe}\"/>");
    }
}

fn verdeckt(nummer: &str) -> String {
    let z: Vec<char> = nummer.chars().filter(|c| !c.is_whitespace()).collect();
    let rest: String = z[z.len().saturating_sub(3)..].iter().collect();
    format!("•••• {rest}")
}

// ---- 1 Kundenkarte ----------------------------------------------------------------------------------

/// Farbiges Kopfband mit Logo-Platz und Anbieter, darunter großes weißes Codefeld (Strichcode quer über die
/// Karte, QR rechts), Karteninhaber und Kundennummer.
fn kundenkarte(k: &Karte, diskret: bool) -> Bild {
    let mut z = Zeichnung::karte(false);
    let (w, h) = (CARD_W, CARD_H);
    let ink = k.farbe.schrift();
    let grund = k.farbe.toenung(0.93);
    z.d.rect(0.0, 0.0, w, h, &grund, "");
    let v = k.farbe.verlauf(&mut z.d);
    z.d.rect(0.0, 0.0, w, 15.0, &v, "");
    marke(&mut z.d, 4.8, 3.4, 8.2, k.kuerzel, "#ffffff", &k.farbe.hex());
    z.d.text(15.6, 8.4, passend(k.einrichtung, 40.0, 4.1, 0.62), 800, ink, k.einrichtung, "letter-spacing=\"-0.05\"");
    z.d.text(15.6, 11.9, 1.9, 600, ink, k.titel, "opacity=\"0.85\" letter-spacing=\"0.1\"");
    let nummer = if diskret { verdeckt(k.nummer) } else { k.nummer.to_string() };
    let inhaber = k.inhaber.to_uppercase();
    if k.format == "qr" {
        let (qx, qy, qs) = (w - 4.6 - 31.0, 18.4, 31.0);
        if diskret { code_verborgen(&mut z.d, qx, qy, qs, qs, true, 1.6); } else { qr_feld(&mut z, qx, qy, qs, k.code, 1.6); }
        etikett(&mut z.d, 5.0, 23.0, "KARTENINHABER", GRAU, "");
        z.d.text(5.0, 27.2, passend(&inhaber, 42.0, 2.8, 0.7), 800, DUNKEL, &inhaber, "letter-spacing=\"0.15\"");
        etikett(&mut z.d, 5.0, 33.4, "KUNDENNUMMER", GRAU, "");
        z.d.text(5.0, 37.8, 3.0, 400, DUNKEL, &nummer, "font-family=\"DejaVu Sans Mono\" letter-spacing=\"0.2\"");
        etikett(&mut z.d, 5.0, 43.8, "GÜLTIG BIS", GRAU, "");
        z.d.text(5.0, 48.0, 2.8, 700, DUNKEL, "12/2028", "");
    } else {
        let (fx, fy, fw, fh) = (4.6, 18.0, w - 9.2, 23.4);
        if diskret { code_verborgen(&mut z.d, fx, fy, fw, fh, false, 1.6); } else {
            z.d.rect(fx, fy, fw, fh, "#ffffff", "rx=\"1.6\"");
            strichcode(&mut z, fx, fy + 1.6, fw, fh - 2.6, 0.55, k.format, k.code, 2.9);
        }
        etikett(&mut z.d, 5.0, 45.6, "KARTENINHABER", GRAU, "");
        z.d.text(5.0, 49.8, passend(&inhaber, 40.0, 2.7, 0.7), 800, DUNKEL, &inhaber, "letter-spacing=\"0.15\"");
        etikett(&mut z.d, w - 5.0, 45.6, "KUNDENNUMMER", GRAU, "text-anchor=\"end\"");
        z.d.text(w - 5.0, 49.8, 2.7, 400, DUNKEL, &nummer, "font-family=\"DejaVu Sans Mono\" text-anchor=\"end\" letter-spacing=\"0.2\"");
    }
    z.fertig(3.18, PX_MM)
}

/// Rückseite: Hausfarbe, Kundennummer, Hinweise und Unterschriftsfeld.
fn kundenkarte_hinten(k: &Karte) -> Bild {
    let mut z = Zeichnung::karte(false);
    let (w, h) = (CARD_W, CARD_H);
    let ink = k.farbe.schrift();
    let v = k.farbe.verlauf(&mut z.d);
    z.d.rect(0.0, 0.0, w, h, &v, "");
    marke(&mut z.d, 4.8, 4.2, 5.6, k.kuerzel, "#ffffff", &k.farbe.hex());
    z.d.text(12.4, 8.6, 2.8, 800, ink, k.einrichtung, "");
    etikett(&mut z.d, w - 5.0, 6.2, "KUNDENNUMMER", ink, "text-anchor=\"end\" opacity=\"0.8\"");
    z.d.text(w - 5.0, 9.8, 2.6, 400, ink, k.nummer, "font-family=\"DejaVu Sans Mono\" text-anchor=\"end\"");
    z.d.rect(4.8, 15.0, 50.0, 8.6, "#ffffff", "rx=\"0.8\"");
    z.d.text(5.6, 26.2, 1.5, 600, ink, "Unterschrift", "opacity=\"0.8\"");
    for (i, zeile) in ["Bitte bei jedem Einkauf an der Kasse vorzeigen.", "Die Karte ist nicht übertragbar.",
                       "Gefunden? Bitte in einer Filiale abgeben."].iter().enumerate() {
        z.d.text(5.0, 33.4 + i as f64 * 3.5, 2.1, 600, ink, zeile, "");
    }
    z.d.text(5.0, h - 4.6, 1.8, 600, ink, "Kundenservice 01234 567890 · Mo–Sa 8–20 Uhr", "opacity=\"0.85\"");
    z.fertig(3.18, PX_MM)
}

// ---- 2 Mitgliedsausweis mit Foto ------------------------------------------------------------------------

struct Ausweis<'a> { k: Karte<'a>, nummer_etikett: &'a str, gueltig: &'a str, fuss_links: &'a str, fuss_rechts: &'a str }

/// Kopfband mit Logo-Platz und Einrichtung, Foto links, Name / Nummer / gültig bis in der Mitte, QR rechts.
fn ausweis(a: &Ausweis, diskret: bool) -> Bild {
    let k = &a.k;
    let mut z = Zeichnung::karte(false);
    let (w, h) = (CARD_W, CARD_H);
    let ink = k.farbe.schrift();
    z.d.rect(0.0, 0.0, w, h, "#fbfbfa", "");
    let v = k.farbe.verlauf(&mut z.d);
    z.d.rect(0.0, 0.0, w, 12.6, &v, "");
    marke(&mut z.d, 4.6, 2.4, 7.8, k.kuerzel, "#ffffff", &k.farbe.hex());
    z.d.text(14.6, 6.9, passend(k.einrichtung, 64.0, 3.3, 0.6), 800, ink, k.einrichtung, "letter-spacing=\"-0.03\"");
    z.d.text(14.6, 10.3, 1.7, 700, ink, k.titel, "letter-spacing=\"0.4\" opacity=\"0.85\"");
    // Fußband in zarter Tönung
    z.d.rect(0.0, h - 7.4, w, 7.4, &k.farbe.toenung(0.86), "");
    let fuss = hex(darker(k.farbe.0, 0.7));
    z.d.text(5.0, h - 2.9, 2.1, 700, &fuss, a.fuss_links, "");
    z.d.text(w - 5.0, h - 2.9, 2.1, 600, &fuss, a.fuss_rechts, "text-anchor=\"end\"");
    // Foto (Platzhalter-Silhouette wie bei den Ausweisen)
    z.d.photo(5.0, 15.6, 19.0, 24.4, None);
    let (vor, nach) = k.inhaber.split_once(' ').unwrap_or(("", k.inhaber));
    let x = 27.0;
    etikett(&mut z.d, x, 18.0, "NAME", GRAU, "");
    z.d.text(x, 21.8, 2.6, 600, DUNKEL, vor, "");
    z.d.text(x, 25.4, passend(&nach.to_uppercase(), 26.0, 3.0, 0.72), 800, DUNKEL, &nach.to_uppercase(), "letter-spacing=\"0.1\"");
    etikett(&mut z.d, x, 30.6, a.nummer_etikett, GRAU, "");
    let nummer = if diskret { verdeckt(k.nummer) } else { k.nummer.to_string() };
    z.d.text(x, 34.4, passend(&nummer, 26.0, 2.7, 0.62), 400, DUNKEL, &nummer, "font-family=\"DejaVu Sans Mono\"");
    etikett(&mut z.d, x, 38.8, "GÜLTIG BIS", GRAU, "");
    z.d.text(x, 42.6, 2.7, 700, DUNKEL, a.gueltig, "");
    let (qx, qy, qs) = (w - 4.6 - 26.0, 15.2, 26.0);
    if diskret { code_verborgen(&mut z.d, qx, qy, qs, qs, true, 1.2); } else {
        // feiner Rahmen, damit das weiße Feld auf dem hellen Grund sichtbar bleibt
        z.d.rect(qx - 0.25, qy - 0.25, qs + 0.5, qs + 0.5, "#e1e4e7", "rx=\"1.4\"");
        qr_feld(&mut z, qx, qy, qs, k.code, 1.2);
    }
    z.fertig(3.18, PX_MM)
}

/// Rückseite: weitere Angaben, Hinweis zum Eigentum, Anschrift, Unterschriftsfeld.
fn ausweis_hinten(a: &Ausweis, zeilen: &[(&str, &str)], hinweis: &[&str]) -> Bild {
    let k = &a.k;
    let mut z = Zeichnung::karte(false);
    let (w, h) = (CARD_W, CARD_H);
    z.d.rect(0.0, 0.0, w, h, "#fbfbfa", "");
    let v = k.farbe.verlauf(&mut z.d);
    z.d.rect(0.0, 0.0, w, 3.2, &v, "");
    for (i, (l, wert)) in zeilen.iter().enumerate() {
        let x = 5.0 + (i % 3) as f64 * 26.5;
        etikett(&mut z.d, x, 9.6, l, GRAU, "");
        z.d.text(x, 13.6, 2.6, 700, DUNKEL, wert, "");
    }
    for (i, t) in hinweis.iter().enumerate() { z.d.text(5.0, 21.0 + i as f64 * 3.3, 2.0, 500, DUNKEL, t, ""); }
    z.d.rect(5.0, 35.4, 46.0, 9.0, "#ffffff", "rx=\"0.8\" stroke=\"#cfd5da\" stroke-width=\"0.25\"");
    z.d.text(5.4, 47.4, 1.5, 600, GRAU, "Unterschrift", "");
    marke(&mut z.d, w - 4.8 - 9.0, h - 4.6 - 9.0, 9.0, k.kuerzel, &k.farbe.hex(), k.farbe.schrift());
    z.fertig(3.18, PX_MM)
}

// ---- 3 App-Code-Karte (hochkant) -------------------------------------------------------------------------

/// Wie der Code-Bildschirm einer Kundenkarten-App: schmales Farbband mit Anbieter, großer QR mittig, Name und Nummer darunter.
fn app_code(k: &Karte, diskret: bool) -> Bild {
    let mut z = Zeichnung::karte(true);
    let (w, h) = (CARD_H, CARD_W);
    let ink = k.farbe.schrift();
    z.d.rect(0.0, 0.0, w, h, "#ffffff", "");
    let v = k.farbe.verlauf(&mut z.d);
    z.d.rect(0.0, 0.0, w, 9.4, &v, "");
    marke(&mut z.d, 4.4, 1.9, 5.6, k.kuerzel, "#ffffff", &k.farbe.hex());
    z.d.text(12.0, 6.2, passend(k.einrichtung, 36.0, 3.1, 0.62), 800, ink, k.einrichtung, "");
    z.d.text(w / 2.0, 15.0, 1.9, 600, GRAU, k.titel, "text-anchor=\"middle\" letter-spacing=\"0.3\"");
    let qs = 43.0;
    let (qx, qy) = ((w - qs) / 2.0, 17.6);
    if diskret { code_verborgen(&mut z.d, qx + 4.0, qy + 4.0, qs - 8.0, qs - 8.0, true, 1.2); } else { qr_feld(&mut z, qx, qy, qs, k.code, 1.2); }
    z.d.text(w / 2.0, 66.4, passend(k.inhaber, 44.0, 3.3, 0.6), 800, DUNKEL, k.inhaber, "text-anchor=\"middle\"");
    let nummer = if diskret { verdeckt(k.nummer) } else { k.nummer.to_string() };
    z.d.text(w / 2.0, 71.4, 3.0, 400, "#2f3a44", &nummer, "font-family=\"DejaVu Sans Mono\" text-anchor=\"middle\" letter-spacing=\"0.25\"");
    z.d.text(w / 2.0, 77.0, 1.8, 500, GRAU, "An der Kasse scannen lassen", "text-anchor=\"middle\"");
    z.d.rect(0.0, h - 2.6, w, 2.6, &k.farbe.hex(), "");
    z.fertig(3.18, PX_MM)
}

// ---- 4 Strichcode-Karte ------------------------------------------------------------------------------------

/// Weiße Karte mit schmalem Kopfband; der Strichcode nimmt fast die ganze Fläche ein, Nummer in Klarschrift.
fn strichcode_karte(k: &Karte, diskret: bool) -> Bild {
    let mut z = Zeichnung::karte(false);
    let (w, h) = (CARD_W, CARD_H);
    let ink = k.farbe.schrift();
    z.d.rect(0.0, 0.0, w, h, "#ffffff", "");
    let v = k.farbe.verlauf(&mut z.d);
    z.d.rect(0.0, 0.0, w, 9.0, &v, "");
    marke(&mut z.d, 4.4, 1.8, 5.4, k.kuerzel, "#ffffff", &k.farbe.hex());
    z.d.text(11.8, 6.1, passend(k.einrichtung, 44.0, 2.9, 0.62), 800, ink, k.einrichtung, "");
    let inhaber = k.inhaber.to_uppercase();
    z.d.text(w - 4.8, 6.0, passend(&inhaber, 26.0, 2.0, 0.7), 700, ink, &inhaber, "text-anchor=\"end\" letter-spacing=\"0.15\" opacity=\"0.92\"");
    if diskret {
        code_verborgen(&mut z.d, 4.0, 13.0, w - 8.0, 26.0, false, 1.2);
        z.d.text(w / 2.0, 47.0, 3.4, 400, DUNKEL, &verdeckt(k.nummer), "font-family=\"DejaVu Sans Mono\" text-anchor=\"middle\"");
    } else {
        strichcode(&mut z, 2.6, 13.2, w - 5.2, 36.4, 0.62, k.format, k.code, 3.5);
    }
    z.fertig(3.18, PX_MM)
}

// ---- 5 Code abspielen (Handy, 1080 × 2160 px) ------------------------------------------------------------

/// Vollbild auf dem Handy: weißer Grund, Kartenname oben, Hinweis „Helligkeit erhöht“, Code maximal groß, Nummer darunter.
fn abspielen(k: &Karte) -> Bild {
    let (w, h) = (1080.0, 2160.0);
    let mut z = Zeichnung { d: Doc::new(w, h), qr: vec![], striche: vec![] };
    z.d.rect(0.0, 0.0, w, h, "#ffffff", "");
    // Statusleiste (neutral)
    z.d.text(64.0, 66.0, 36.0, 600, DUNKEL, "12:30", "");
    let _ = write!(z.d.body, "<g fill=\"{DUNKEL}\"><rect x=\"880\" y=\"46\" width=\"9\" height=\"20\" rx=\"2\"/><rect x=\"896\" y=\"38\" width=\"9\" height=\"28\" rx=\"2\"/><rect x=\"912\" y=\"30\" width=\"9\" height=\"36\" rx=\"2\"/>\
        <rect x=\"944\" y=\"32\" width=\"62\" height=\"34\" rx=\"8\" fill=\"none\" stroke=\"{DUNKEL}\" stroke-width=\"4\"/><rect x=\"951\" y=\"39\" width=\"46\" height=\"20\" rx=\"4\"/><rect x=\"1009\" y=\"42\" width=\"6\" height=\"14\" rx=\"2\"/></g>");
    // Zurück und Schließen
    let _ = write!(z.d.body, "<path d=\"M92 166l-30 30 30 30\" fill=\"none\" stroke=\"{DUNKEL}\" stroke-width=\"8\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>");
    // Karte: Marke, Name, Titel
    marke(&mut z.d, w / 2.0 - 52.0, 128.0, 104.0, k.kuerzel, &k.farbe.hex(), k.farbe.schrift());
    z.d.text(w / 2.0, 318.0, passend(k.einrichtung, 860.0, 60.0, 0.6), 800, DUNKEL, k.einrichtung, "text-anchor=\"middle\"");
    z.d.text(w / 2.0, 370.0, 34.0, 600, GRAU, k.titel, "text-anchor=\"middle\"");
    // Hinweis „Helligkeit erhöht“ mit Sonnenzeichen
    z.d.rect(w / 2.0 - 250.0, 420.0, 500.0, 76.0, "#fff3d1", "rx=\"38\"");
    let (sx, sy) = (w / 2.0 - 175.0, 458.0);
    let mut strahlen = String::new();
    for i in 0..8 {
        let a = i as f64 * std::f64::consts::PI / 4.0;
        let _ = write!(strahlen, "M{:.1} {:.1}L{:.1} {:.1}", sx + a.cos() * 17.0, sy + a.sin() * 17.0, sx + a.cos() * 25.0, sy + a.sin() * 25.0);
    }
    let _ = write!(z.d.body, "<circle cx=\"{sx}\" cy=\"{sy}\" r=\"11\" fill=\"#8a5a00\"/><path d=\"{strahlen}\" stroke=\"#8a5a00\" stroke-width=\"5\" stroke-linecap=\"round\"/>");
    z.d.text(sx + 46.0, 470.0, 34.0, 700, "#6b4500", "Helligkeit erhöht", "");
    // Code
    if k.format == "qr" {
        let s = 960.0;
        qr_feld(&mut z, (w - s) / 2.0, 560.0, s, k.code, 24.0);
    } else {
        strichcode(&mut z, 20.0, 720.0, w - 40.0, 600.0, 8.4, k.format, k.code, 64.0);
    }
    z.d.text(w / 2.0, 1640.0, passend(k.inhaber, 900.0, 56.0, 0.6), 800, DUNKEL, k.inhaber, "text-anchor=\"middle\"");
    z.d.text(w / 2.0, 1736.0, 64.0, 400, "#2f3a44", k.nummer, "font-family=\"DejaVu Sans Mono\" text-anchor=\"middle\" letter-spacing=\"6\"");
    z.d.text(w / 2.0, 1960.0, 34.0, 500, GRAU, "Code an den Scanner halten", "text-anchor=\"middle\"");
    z.d.rect(w / 2.0 - 180.0, 2100.0, 360.0, 12.0, "#c4cad0", "rx=\"6\"");
    z.fertig(0.0, 1.0)
}

// ---- Rastern und Prüfen ---------------------------------------------------------------------------------------

fn groesse(svg: &str) -> (f64, f64) {
    let zahl = |k: &str| svg.split(&format!(" {k}=\"")).nth(1).and_then(|r| r.split('"').next()).and_then(|x| x.parse::<f64>().ok()).unwrap_or(1.0);
    (zahl("width"), zahl("height"))
}

/// Rastert mit `px` Pixeln je SVG-Einheit; liefert Breite, Höhe, vormultipliziertes RGBA.
fn rastern(svg: &str, px: f64) -> (u32, u32, Vec<u8>) {
    let (sw, sh) = groesse(svg);
    let (w, h) = ((sw * px).round() as u32, (sh * px).round() as u32);
    let b = crate::card::rasterize(svg, w, h).expect("rastern");
    (w, h, b.as_bytes().to_vec())
}

fn png(w: u32, h: u32, rgba: Vec<u8>) -> Vec<u8> {
    resvg::tiny_skia::Pixmap::from_vec(rgba, resvg::tiny_skia::IntSize::from_wh(w, h).unwrap()).unwrap().encode_png().unwrap()
}

/// Grauwerte auf weißem Grund (durchsichtige Ecken werden weiß).
fn grau(rgba: &[u8]) -> Vec<u8> {
    rgba.chunks(4).map(|p| ((p[0] as u32 * 77 + p[1] as u32 * 150 + p[2] as u32 * 29) >> 8).saturating_add(255 - p[3] as u32).min(255) as u8).collect()
}

fn qr_lesen(g: &[u8], w: u32, h: u32) -> Vec<String> {
    let mut img = rqrr::PreparedImage::prepare_from_greyscale(w as usize, h as usize, |x, y| g[y * w as usize + x]);
    img.detect_grids().into_iter().filter_map(|gr| gr.decode().ok().map(|(_, s)| s)).collect()
}

const EAN_L: [&str; 10] = ["0001101", "0011001", "0010011", "0111101", "0100011", "0110001", "0101111", "0111011", "0110111", "0001011"];
const EAN_PARITAET: [&str; 10] = ["LLLLLL", "LLGLGG", "LLGGLG", "LLGGGL", "LGLLGG", "LGGLLG", "LGGGLL", "LGLGLG", "LGLGGL", "LGGLGL"];

fn kette(b: &[bool]) -> String { b.iter().map(|&x| if x { '1' } else { '0' }).collect() }

/// EAN-13 aus 95 Modulen dekodieren (eigene Tabellen, Prüfziffer wird nachgerechnet).
fn ean_dekodieren(bits: &[bool]) -> Option<String> {
    if bits.len() != 95 { return None; }
    let s = |a: usize, b: usize| kette(&bits[a..b]);
    if s(0, 3) != "101" || s(45, 50) != "01010" || s(92, 95) != "101" { return None; }
    let r = |l: &str| l.chars().map(|c| if c == '1' { '0' } else { '1' }).collect::<String>();
    let g = |l: &str| r(l).chars().rev().collect::<String>();
    let (mut z, mut par) = (vec![], String::new());
    for k in 0..6 {
        let t = s(3 + 7 * k, 10 + 7 * k);
        if let Some(d) = EAN_L.iter().position(|l| *l == t) { z.push(d as u8); par.push('L'); }
        else { z.push(EAN_L.iter().position(|l| g(*l) == t)? as u8); par.push('G'); }
    }
    let mut alle = vec![EAN_PARITAET.iter().position(|p| *p == par)? as u8];
    alle.extend(z);
    for k in 0..6 { let t = s(50 + 7 * k, 57 + 7 * k); alle.push(EAN_L.iter().position(|l| r(*l) == t)? as u8); }
    (crate::strichcode::ean13_check(&alle[..12]) == alle[12]).then(|| alle.iter().map(|d| (b'0' + d) as char).collect())
}

/// Code 128 (Zeichensatz B) dekodieren; Zeichentabelle aus den Mustern des Kodierers, Prüfzeichen nachgerechnet.
fn c128_dekodieren(bits: &[bool]) -> Option<String> {
    if bits.len() < 35 || (bits.len() - 13) % 11 != 0 { return None; }
    let mut tab = std::collections::HashMap::new();
    for b in 32u8..=126 { let c = crate::strichcode::code128(&(b as char).to_string())?; tab.insert(kette(&c[11..22]), b - 32); }
    let probe = crate::strichcode::code128("A")?;
    if kette(&bits[..11]) != kette(&probe[..11]) || kette(&bits[bits.len() - 13..]) != kette(&probe[probe.len() - 13..]) { return None; }
    let n = (bits.len() - 13) / 11;
    let daten: Vec<u8> = (1..n - 1).map(|i| tab.get(&kette(&bits[i * 11..i * 11 + 11])).copied()).collect::<Option<_>>()?;
    let text: String = daten.iter().map(|v| (v + 32) as char).collect();
    // Prüfzeichen: Muster muss dem Wert (104 + Σ i·Wert) mod 103 entsprechen
    let soll = crate::strichcode::code128(&text)?;
    (kette(&soll[(n - 1) * 11..n * 11]) == kette(&bits[(n - 1) * 11..n * 11])).then_some(text)
}

/// Strichcode aus einer Pixelzeile lesen: Laufweiten → Module → Zeichen; Ruhezonen nachmessen.
fn strich_lesen(g: &[u8], w: u32, px: f64, l: &Lage) -> Result<String, String> {
    let w = w as usize;
    let y = (l.y_mitte * px).round() as usize;
    let zeile = &g[y * w..(y + 1) * w];
    let dunkel = |x: usize| zeile[x] < 128;
    let (xa, xe) = (((l.x_links - 2.0 * l.ruhe_l as f64 * (l.x_rechts - l.x_links) / l.module as f64) * px).max(0.0) as usize,
                    (((l.x_rechts + 2.0 * l.ruhe_r as f64 * (l.x_rechts - l.x_links) / l.module as f64) * px) as usize).min(w - 1));
    let erste = (xa..=xe).find(|&x| dunkel(x)).ok_or("kein Strich gefunden")?;
    let letzte = (xa..=xe).rev().find(|&x| dunkel(x)).ok_or("kein Strich gefunden")?;
    let mpx = (letzte + 1 - erste) as f64 / l.module as f64;
    // Ruhezonen: helle Pixel vor dem ersten und nach dem letzten Strich bis zum nächsten dunklen bzw. farbigen Pixel
    let hell = |x: usize| zeile[x] > 200;
    let ruhe_l = (0..erste).rev().take_while(|&x| hell(x)).count() as f64 / mpx;
    let ruhe_r = (letzte + 1..w).take_while(|&x| hell(x)).count() as f64 / mpx;
    let mut bits = vec![];
    let mut x = erste;
    while x <= letzte {
        let d = dunkel(x);
        let a = x;
        while x <= letzte && dunkel(x) == d { x += 1; }
        for _ in 0..((x - a) as f64 / mpx).round().max(1.0) as usize { bits.push(d); }
    }
    let gelesen = match l.format { "ean13" => ean_dekodieren(&bits), _ => c128_dekodieren(&bits) }.ok_or(format!("nicht dekodierbar ({} Module statt {})", bits.len(), l.module))?;
    if gelesen != l.wert { return Err(format!("falsch gelesen: {gelesen}")); }
    if ruhe_l < l.ruhe_l as f64 - 0.5 || ruhe_r < l.ruhe_r as f64 - 0.5 { return Err(format!("Ruhezone zu klein: {ruhe_l:.1}/{ruhe_r:.1} Module")); }
    let name = if l.format == "ean13" { "EAN-13" } else { "Code 128" };
    Ok(format!("{name} „{gelesen}“ gelesen, Modul {mpx:.1} px, Ruhezone {ruhe_l:.0}/{ruhe_r:.0} Module"))
}

/// Alle Codes eines Bildes in der Auflösung `px` prüfen; Ergebnisse als Textzeilen, Fehler als Err.
fn pruefen(b: &Bild, w: u32, h: u32, rgba: &[u8], px: f64) -> Result<Vec<String>, String> {
    let g = grau(rgba);
    let mut out = vec![];
    if !b.qr.is_empty() {
        let gelesen = qr_lesen(&g, w, h);
        for q in &b.qr {
            if !gelesen.contains(q) { return Err(format!("QR „{q}“ bei {w} px nicht lesbar (gelesen: {gelesen:?})")); }
            out.push(format!("QR „{q}“ gelesen ({w} × {h} px)"));
        }
    }
    for l in &b.striche { out.push(strich_lesen(&g, w, px, l).map_err(|e| format!("{e} ({w} px)"))?); }
    Ok(out)
}

// ---- Übersicht ---------------------------------------------------------------------------------------------------

fn uebersicht(abschnitte: &[(&str, Vec<(&str, &[u8], u32, u32)>)], telefone: &[(&str, &[u8])]) -> String {
    use base64::Engine;
    let b64 = |p: &[u8]| base64::engine::general_purpose::STANDARD.encode(p);
    let (rand, luecke, karte_b) = (70.0, 44.0, 540.0);
    let mut body = String::new();
    let text = |body: &mut String, x: f64, y: f64, s: f64, gew: u32, farbe: &str, t: &str| {
        let _ = write!(body, "<text x=\"{x:.1}\" y=\"{y:.1}\" font-family=\"Manrope\" font-size=\"{s}\" font-weight=\"{gew}\" fill=\"{farbe}\">{}</text>", esc(t));
    };
    text(&mut body, rand, 96.0, 54.0, 800, DUNKEL, "Cardfold · Entwürfe für Karten mit QR- und Strichcode");
    text(&mut body, rand, 146.0, 28.0, 500, GRAU, "Musterdaten, Farben frei wählbar; Logo-Platz mit neutraler Platzhaltermarke. Alle Codes im Bild mit rqrr bzw. Pixelzeilen-Dekodierer geprüft.");
    let mut y = 220.0;
    let mut breite_links: f64 = 0.0;
    for (titel, bilder) in abschnitte {
        text(&mut body, rand, y + 30.0, 36.0, 800, DUNKEL, *titel);
        y += 62.0;
        let mut x = rand;
        let mut zeile_h: f64 = 0.0;
        for (name, p, pw, ph) in bilder {
            let s = karte_b / (*pw).max(*ph) as f64;
            let (bw, bh) = (*pw as f64 * s, *ph as f64 * s);
            text(&mut body, x, y + 26.0, 24.0, 600, "#33404d", *name);
            let _ = write!(body, "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{bw:.1}\" height=\"{bh:.1}\" rx=\"{:.1}\" fill=\"#000000\" opacity=\"0.10\"/>", x + 3.0, y + 45.0, bw * 3.18 / 85.6);
            let _ = write!(body, "<image x=\"{x:.1}\" y=\"{:.1}\" width=\"{bw:.1}\" height=\"{bh:.1}\" xlink:href=\"data:image/png;base64,{}\"/>", y + 40.0, b64(*p));
            x += bw + luecke;
            zeile_h = zeile_h.max(bh + 40.0);
        }
        breite_links = breite_links.max(x - luecke);
        y += zeile_h + 56.0;
    }
    // Handyansichten rechts
    let tx = breite_links + 110.0;
    text(&mut body, tx, 250.0, 36.0, 800, DUNKEL, "5 Code abspielen (Handy, Vollbild)");
    let (tw, th) = (520.0, 1040.0);
    for (i, (name, p)) in telefone.iter().enumerate() {
        let x = tx + i as f64 * (tw + 70.0);
        text(&mut body, x, 308.0, 24.0, 600, "#33404d", *name);
        let _ = write!(body, "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"56\" fill=\"#1f2429\"/>", x - 18.0, 330.0 - 18.0 + 10.0, tw + 36.0, th + 36.0);
        let _ = write!(body, "<clipPath id=\"t{i}\"><rect x=\"{x:.1}\" y=\"340\" width=\"{tw}\" height=\"{th}\" rx=\"40\"/></clipPath><image x=\"{x:.1}\" y=\"340\" width=\"{tw}\" height=\"{th}\" clip-path=\"url(#t{i})\" xlink:href=\"data:image/png;base64,{}\"/>", b64(*p));
    }
    let gesamt_b = tx + telefone.len() as f64 * (tw + 70.0) + rand - 70.0;
    let gesamt_h = y.max(340.0 + th + 120.0);
    format!("<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{gesamt_b:.0}\" height=\"{gesamt_h:.0}\" viewBox=\"0 0 {gesamt_b:.0} {gesamt_h:.0}\"><rect width=\"100%\" height=\"100%\" fill=\"#eef1f4\"/>{body}</svg>")
}

// ---- Test ----------------------------------------------------------------------------------------------------------

#[test]
#[ignore]
fn code_karten_vorschau() {
    let Ok(dir) = std::env::var("CARDFOLD_CODE_PNG") else { return };
    std::fs::create_dir_all(&dir).unwrap();
    let markt = Farbe(0x1E7A5A);
    let ean = { let (_, t) = crate::strichcode::ean13("240177883105").unwrap(); t };
    let kunde_strich = Karte { farbe: markt, einrichtung: "Mustermarkt", kuerzel: "MM", titel: "Kundenkarte", inhaber: "Erika Musterfrau",
        nummer: "2401 7788 3105", code: &ean, format: "ean13" };
    let kunde_qr = Karte { code: "MM*2401778831052", format: "qr", ..kunde_strich.clone() };
    let verein = Ausweis {
        k: Karte { farbe: Farbe(0x962B36), einrichtung: "Turnverein Musterstadt", kuerzel: "TV", titel: "MITGLIEDSAUSWEIS", inhaber: "Erika Musterfrau",
            nummer: "0471-2026", code: "TVM;MITGLIED;0471-2026;MUSTERFRAU;ERIKA;2027-12-31", format: "qr" },
        nummer_etikett: "MITGLIEDSNUMMER", gueltig: "31.12.2027", fuss_links: "Abteilung Leichtathletik", fuss_rechts: "Mitglied seit 2019" };
    let schule = Ausweis {
        k: Karte { farbe: Farbe(0x1F4F8F), einrichtung: "Musterschule Musterstadt", kuerzel: "MS", titel: "SCHÜLERAUSWEIS", inhaber: "Erika Musterfrau",
            nummer: "S-2026-0815", code: "MSM;SCHUELER;S-2026-0815;MUSTERFRAU;ERIKA;2027-07-31", format: "qr" },
        nummer_etikett: "AUSWEISNUMMER", gueltig: "31.07.2027", fuss_links: "Klasse 9b", fuss_rechts: "Schuljahr 2026/27" };
    let app = Karte { farbe: markt, einrichtung: "Mustermarkt", kuerzel: "MM", titel: "MEINE KUNDENKARTE", inhaber: "Erika Musterfrau",
        nummer: "2401 7788 3105", code: "MM*2401778831052", format: "qr" };
    let ean2 = { let (_, t) = crate::strichcode::ean13("290412345678").unwrap(); t };
    let drogerie = Karte { farbe: Farbe(0x6A3FA0), einrichtung: "Musterdrogerie", kuerzel: "MD", titel: "Kundenkarte", inhaber: "Erika Musterfrau",
        nummer: "2904 1234 5678", code: &ean2, format: "ean13" };
    let bibliothek = Karte { farbe: Farbe(0x0F5E73), einrichtung: "Stadtbibliothek Musterstadt", kuerzel: "SB", titel: "Leseausweis", inhaber: "Erika Musterfrau",
        nummer: "BIB-0471-2026", code: "BIB-0471-2026", format: "code128" };

    let entwuerfe: Vec<(&str, Bild)> = vec![
        ("Kundenkarte Strichcode vorn", kundenkarte(&kunde_strich, false)),
        ("Kundenkarte QR vorn", kundenkarte(&kunde_qr, false)),
        ("Kundenkarte hinten", kundenkarte_hinten(&kunde_strich)),
        ("Kundenkarte Kachel", kundenkarte(&kunde_qr, true)),
        ("Mitgliedsausweis Verein vorn", ausweis(&verein, false)),
        ("Mitgliedsausweis Verein hinten", ausweis_hinten(&verein, &[("GEBURTSDATUM", "12.08.1984"), ("MITGLIED SEIT", "01.03.2019"), ("BEITRAG", "jährlich")],
            &["Der Ausweis ist nicht übertragbar und bleibt Eigentum des Vereins.", "Gefunden? Bitte zurück an: Turnverein Musterstadt,", "Sportplatzweg 1, 12345 Musterstadt"])),
        ("Mitgliedsausweis Schule vorn", ausweis(&schule, false)),
        ("Mitgliedsausweis Schule hinten", ausweis_hinten(&schule, &[("GEBURTSDATUM", "12.08.2012"), ("KLASSE", "9b"), ("SCHULJAHR", "2026/27")],
            &["Der Ausweis ist nur mit Lichtbild gültig und nicht übertragbar.", "Gefunden? Bitte zurück an: Musterschule Musterstadt,", "Schulstraße 5, 12345 Musterstadt"])),
        ("Mitgliedsausweis Kachel", ausweis(&verein, true)),
        ("App-Code-Karte vorn", app_code(&app, false)),
        ("App-Code-Karte Kachel", app_code(&app, true)),
        ("Strichcode-Karte EAN-13 vorn", strichcode_karte(&drogerie, false)),
        ("Strichcode-Karte Code 128 vorn", strichcode_karte(&bibliothek, false)),
        ("Strichcode-Karte Kachel", strichcode_karte(&drogerie, true)),
        ("Code abspielen QR", abspielen(&app)),
        ("Code abspielen Strichcode", abspielen(&kunde_strich)),
    ];
    let mut pngs: Vec<(&str, Vec<u8>, u32, u32)> = vec![];
    let mut fehler = vec![];
    for (name, b) in &entwuerfe {
        let (w, h, rgba) = rastern(&b.svg, b.einheit_px);
        match pruefen(b, w, h, &rgba, b.einheit_px) {
            Ok(z) => for t in z { println!("{name}: {t}"); },
            Err(e) => fehler.push(format!("{name}: {e}")),
        }
        // Gegenprobe in halber Auflösung (Kartenbild in der Liste bzw. kleines Handy)
        let halb = b.einheit_px / 2.0;
        let (w2, h2, rgba2) = rastern(&b.svg, halb);
        match pruefen(b, w2, h2, &rgba2, halb) {
            Ok(z) => for t in z { println!("{name} (halbe Auflösung): {t}"); },
            Err(e) => fehler.push(format!("{name} (halbe Auflösung): {e}")),
        }
        let p = png(w, h, rgba);
        std::fs::write(format!("{dir}/{name}.png"), &p).unwrap();
        pngs.push((*name, p, w, h));
    }
    let finde = |n: &str| pngs.iter().find(|p| p.0 == n).map(|p| (p.0, p.1.as_slice(), p.2, p.3)).unwrap();
    let abschnitte = vec![
        ("1 Kundenkarte", vec![finde("Kundenkarte Strichcode vorn"), finde("Kundenkarte QR vorn"), finde("Kundenkarte hinten"), finde("Kundenkarte Kachel")]),
        ("2 Mitgliedsausweis mit Foto (Verein, Schule)", vec![finde("Mitgliedsausweis Verein vorn"), finde("Mitgliedsausweis Verein hinten"), finde("Mitgliedsausweis Schule vorn"), finde("Mitgliedsausweis Kachel")]),
        ("3 App-Code-Karte (hochkant)", vec![finde("App-Code-Karte vorn"), finde("App-Code-Karte Kachel")]),
        ("4 Strichcode-Karte", vec![finde("Strichcode-Karte EAN-13 vorn"), finde("Strichcode-Karte Code 128 vorn"), finde("Strichcode-Karte Kachel")]),
    ];
    let telefone = [("QR-Code", finde("Code abspielen QR").1), ("Strichcode (EAN-13)", finde("Code abspielen Strichcode").1)];
    let svg = uebersicht(&abschnitte, &telefone);
    let (w, h, rgba) = rastern(&svg, 1.0);
    let b = Bild { svg: String::new(), einheit_px: 1.0, qr: vec!["MM*2401778831052".into(), "TVM;MITGLIED;0471-2026;MUSTERFRAU;ERIKA;2027-12-31".into()], striche: vec![] };
    match pruefen(&b, w, h, &rgba, 1.0) { Ok(z) => for t in z { println!("Übersicht: {t}"); }, Err(e) => println!("Übersicht (nur zur Info): {e}") }
    std::fs::write(format!("{dir}/Übersicht Code-Karten.png"), png(w, h, rgba)).unwrap();
    assert!(fehler.is_empty(), "nicht lesbar:\n{}", fehler.join("\n"));
}
