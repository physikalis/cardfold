//! QR- und Strichcodes lesen (Kunden- und Mitgliedskarten): aus einem Graustufenbild (Kamerabild am Handy,
//! Bilddatei am PC), offline: QR mit `rqrr`, Strichcodes (EAN-13, EAN-8, UPC-A, Code 128, Code 39) mit `rxing`
//! (Apache-2.0, reines Rust); EAN- und UPC-Prüfziffern werden nachgerechnet.
//! Gemeinsam für PC (src/main.rs) und Handy (android/rust/src/lib.rs).

use rxing::BarcodeFormat;
use std::collections::HashSet;

/// Ein gelesener Code: Art wie im Feld „Barcode Format“ („qr“, „ean13“ …) und Inhalt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gelesen { pub format: &'static str, pub text: String }

fn art(f: &BarcodeFormat) -> Option<&'static str> {
    Some(match f {
        BarcodeFormat::QR_CODE => "qr",
        BarcodeFormat::EAN_13 => "ean13",
        BarcodeFormat::EAN_8 => "ean8",
        BarcodeFormat::UPC_A => "upca",
        BarcodeFormat::CODE_128 => "code128",
        BarcodeFormat::CODE_39 => "code39",
        _ => return None,
    })
}

fn hinweise() -> rxing::DecodeHints {
    let mut h = rxing::DecodeHints::default();
    h.PossibleFormats = Some(HashSet::from([BarcodeFormat::EAN_13, BarcodeFormat::EAN_8, BarcodeFormat::UPC_A,
                                            BarcodeFormat::CODE_128, BarcodeFormat::CODE_39]));
    h.TryHarder = Some(true);
    h
}

/// Ein Graustufenbild (eine Zeile = `breite` Bytes) nach einem Code absuchen: QR mit rqrr (wie die übrigen
/// QR-Leser der App), Strichcodes mit rxing; EAN/UPC nur mit stimmender Prüfziffer.
/// rxing ist ohne Zeichensatztabellen gebaut (Lizenz), deshalb liest es hier keine QR-Codes.
pub fn lesen_grau(g: &[u8], breite: u32, hoehe: u32) -> Option<Gelesen> {
    if breite == 0 || hoehe == 0 || g.len() < (breite * hoehe) as usize { return None; }
    let (w, h) = (breite as usize, hoehe as usize);
    let mut p = rqrr::PreparedImage::prepare_from_greyscale(w, h, |x, y| g[y * w + x]);
    if let Some(s) = p.detect_grids().into_iter().find_map(|gr| gr.decode().ok()).map(|(_, s)| s) {
        return Some(Gelesen { format: "qr", text: s });
    }
    let r = rxing::helpers::detect_in_luma_slice_with_hints(g, breite, hoehe, None, &mut hinweise()).ok()?;
    let f = art(r.getBarcodeFormat())?;
    let text = r.getText().to_string();
    (!text.is_empty() && crate::strichcode::pruefziffer_ok(f, &text)).then_some(Gelesen { format: f, text })
}

/// Halb so großes Graustufenbild (Mittelwert aus 2 × 2 Pixeln).
fn halbieren(g: &[u8], w: usize, h: usize) -> (Vec<u8>, usize, usize) {
    let (w2, h2) = (w / 2, h / 2);
    let mut out = Vec::with_capacity(w2 * h2);
    for y in 0..h2 {
        for x in 0..w2 {
            let s = g[2 * y * w + 2 * x] as u32 + g[2 * y * w + 2 * x + 1] as u32 + g[(2 * y + 1) * w + 2 * x] as u32 + g[(2 * y + 1) * w + 2 * x + 1] as u32;
            out.push((s / 4) as u8);
        }
    }
    (out, w2, h2)
}

/// Code in einer Bilddatei (PNG, JPEG): große Bilder zusätzlich verkleinert. Err = Bild nicht lesbar.
pub fn lesen_bild(bytes: &[u8]) -> Result<Option<Gelesen>, ()> {
    let img = image::load_from_memory(bytes).map_err(|_| ())?.to_luma8();
    let (mut w, mut h) = (img.width() as usize, img.height() as usize);
    let mut g = img.into_raw();
    if let Some(c) = lesen_grau(&g, w as u32, h as u32) { return Ok(Some(c)); }
    while w.max(h) > 1400 {
        let (g2, w2, h2) = halbieren(&g, w, h);
        (g, w, h) = (g2, w2, h2);
        if let Some(c) = lesen_grau(&g, w as u32, h as u32) { return Ok(Some(c)); }
    }
    Ok(None)
}

/// Ein Kamerabild (Y-Ebene mit Zeilenabstand `stride`): „Art\nInhalt“ oder None.
pub fn kamerabild(y: &[u8], w: u32, h: u32, stride: u32) -> Option<String> {
    let (wu, hu, su) = (w as usize, h as usize, stride.max(w) as usize);
    if y.len() < su * (hu - 1) + wu { return None; }
    let g: Vec<u8> = if su == wu { y[..wu * hu].to_vec() } else { (0..hu).flat_map(|r| y[r * su..r * su + wu].iter().copied()).collect() };
    lesen_grau(&g, w, h).map(|c| format!("{}\n{}", c.format, c.text))
}

/// Gegenstück zu [`kamerabild`]: „Art\nInhalt“ zerlegen (ohne Art = QR).
pub fn zerlegen(s: &str) -> Gelesen {
    match s.split_once('\n') {
        Some((f, t)) if !crate::strichcode::format_name(f).is_empty() => {
            let f = ["qr", "ean13", "ean8", "upca", "code128", "code39"].into_iter().find(|x| *x == f).unwrap_or("qr");
            Gelesen { format: f, text: t.to_string() }
        }
        _ => Gelesen { format: "qr", text: s.to_string() },
    }
}

/// Gelesenen Code in eine Kunden- bzw. Mitgliedskarte übernehmen: Inhalt und Art, bei Strichcodes aus
/// Ziffern zusätzlich die Nummer, wenn sie noch leer ist. Rückgabe: geänderte Feldschlüssel.
pub fn uebernehmen(e: &mut crate::vault::Entry, c: &Gelesen) -> Vec<String> {
    let mut neu = vec![];
    let mut setze = |e: &mut crate::vault::Entry, k: &str, v: &str| { if e.get(k) != Some(v) { e.set(k, v); neu.push(k.to_string()); } };
    setze(e, "Barcode Value", &c.text);
    setze(e, "Barcode Format", c.format);
    let nummer = if e.type_id == "membership" { "Member Number" } else { "Customer Number" };
    if c.format != "qr" && e.get(nummer).is_none_or(|v| v.trim().is_empty()) {
        let t = c.text.trim();
        if !t.is_empty() && t.chars().count() <= 24 { setze(e, nummer, t); }
    }
    neu
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zerlegen_und_pruefziffer() {
        assert_eq!(zerlegen("ean13\n4006381333931"), Gelesen { format: "ean13", text: "4006381333931".into() });
        assert_eq!(zerlegen("WIFI:S:x;;"), Gelesen { format: "qr", text: "WIFI:S:x;;".into() });
        assert_eq!(zerlegen("qr\nA\nB"), Gelesen { format: "qr", text: "A\nB".into() });
        assert!(crate::strichcode::pruefziffer_ok("ean13", "4006381333931"));
        assert!(!crate::strichcode::pruefziffer_ok("ean13", "4006381333932"));
        assert!(crate::strichcode::pruefziffer_ok("ean8", "96385074"));
        assert!(!crate::strichcode::pruefziffer_ok("ean8", "96385075"));
        assert!(crate::strichcode::pruefziffer_ok("upca", "036000291452"));
        assert!(!crate::strichcode::pruefziffer_ok("upca", "036000291453"));
        assert!(crate::strichcode::pruefziffer_ok("code128", "BIB-0471"));
        assert!(lesen_grau(&[255u8; 64 * 64], 64, 64).is_none());
    }

    // ---- Rundlauf: Kartenbild → Decoder --------------------------------------------------------------

    use crate::codekarte::{self, Daten, Gestaltung};

    fn muster(g: Gestaltung, format: &str, code: &str) -> Daten {
        Daten {
            gestaltung: g, farbe: 0x1E7A5A, logo: None, foto: None, einrichtung: "Mustermarkt".into(), kuerzel: "MM".into(),
            titel: "Kundenkarte".into(), inhaber: "Erika Musterfrau".into(), inhaber_etikett: "Karteninhaber".into(),
            nummer: "2401 7788 3105".into(), nummer_etikett: "Kundennummer".into(), gueltig: "12/2028".into(), gueltig_etikett: "Gültig bis".into(),
            code: code.into(), format: format.into(), fuss_links: "Abteilung Leichtathletik".into(), fuss_rechts: "Mitglied seit 2019".into(),
            zeilen: vec![("Geburtsdatum".into(), "12.08.1984".into())], hinweise: vec!["Bitte an der Kasse vorzeigen.".into()],
            service: "Service 01234 567890".into(), unterschrift: "Unterschrift".into(), scan_hinweis: "An der Kasse scannen lassen".into(),
        }
    }

    /// Größe der SVG (width/height-Attribute).
    fn groesse(svg: &str) -> (f64, f64) {
        let zahl = |k: &str| svg.split(&format!(" {k}=\"")).nth(1).and_then(|r| r.split('"').next()).and_then(|x| x.parse::<f64>().ok()).unwrap_or(1.0);
        (zahl("width"), zahl("height"))
    }

    /// Rastern mit `px` Bildpunkten je Einheit und als Graustufen auf weißem Grund.
    pub(crate) fn grau(svg: &str, px: f64) -> (Vec<u8>, u32, u32, Vec<u8>) {
        let (sw, sh) = groesse(svg);
        let (w, h) = ((sw * px).round() as u32, (sh * px).round() as u32);
        let b = crate::card::rasterize(svg, w, h).expect("rastern");
        let rgba = b.as_bytes().to_vec();
        let g = rgba.chunks(4).map(|p| ((p[0] as u32 * 77 + p[1] as u32 * 150 + p[2] as u32 * 29) >> 8).saturating_add(255 - p[3] as u32).min(255) as u8).collect();
        (g, w, h, rgba)
    }

    pub(crate) const MUSTER: [(&str, &str); 6] = [
        ("qr", "MM*2401778831052"), ("ean13", "2401778831052"), ("ean8", "96385074"), ("upca", "036000291452"),
        ("code128", "BIB-0471-2026"), ("code39", "TVM-0471"),
    ];

    #[test]
    fn rundlauf_karten_je_format() {
        let mut fehler = vec![];
        let mut n = 0;
        for g in [Gestaltung::Kunde, Gestaltung::Mitglied, Gestaltung::App, Gestaltung::Strich] {
            for (f, wert) in MUSTER {
                let svg = codekarte::svg(&muster(g, f, wert), false, false);
                // 14 px/mm (Detailansicht) und 9 px/mm (kleineres Kartenbild)
                for px in [14.0, 9.0] {
                    let (grau, w, h, _) = grau(&svg, px);
                    n += 1;
                    match lesen_grau(&grau, w, h) {
                        Some(c) if c.format == f && c.text == wert => {}
                        // Mitgliedsausweis: Strichcode im 26-mm-Feld ist nur bei voller Auflösung zuverlässig
                        None if g == Gestaltung::Mitglied && f != "qr" && px < 10.0 => {}
                        x => fehler.push(format!("{g:?} {f} bei {px} px/mm: {x:?}")),
                    }
                }
            }
        }
        assert!(fehler.is_empty(), "{n} Bilder, nicht gelesen:\n{}", fehler.join("\n"));
    }

    #[test]
    fn kachel_ohne_lesbaren_code() {
        for g in [Gestaltung::Kunde, Gestaltung::Mitglied, Gestaltung::App, Gestaltung::Strich] {
            for (f, wert) in MUSTER {
                let k = muster(g, f, wert);
                let svg = codekarte::svg(&k, false, true);
                let (grau, w, h, _) = grau(&svg, 14.0);
                assert!(lesen_grau(&grau, w, h).is_none(), "{g:?} {f}: Kachel zeigt einen lesbaren Code");
                assert!(!svg.contains("2401 7788 3105"), "{g:?} {f}: volle Nummer in der Kachel");
                assert!(svg.contains("•••• 105"), "{g:?} {f}: gekürzte Nummer fehlt");
            }
        }
    }

    #[test]
    fn rueckseiten_zeichnen() {
        for g in [Gestaltung::Kunde, Gestaltung::Mitglied, Gestaltung::App, Gestaltung::Strich] {
            let svg = codekarte::svg(&muster(g, "qr", "X"), true, false);
            assert!(svg.contains("Unterschrift") || g == Gestaltung::App, "{g:?}");
            assert!(svg.contains("Bitte an der Kasse vorzeigen."), "{g:?}");
            let (grau, w, h, _) = grau(&svg, 6.0);
            assert!(w > 0 && h > 0 && grau.iter().any(|p| *p < 128));
        }
    }

    #[test]
    fn abspielen_je_format() {
        for (f, wert) in MUSTER {
            assert!(codekarte::abspielbar(f, wert), "{f}");
            // Handy hochkant (1080 px breit) und kleines Fenster
            for (w, h) in [(1000u32, 1300u32), (420, 600)] {
                let (svg, hoch) = codekarte::abspiel_svg(f, wert, w, h).expect(f);
                let (grau, bw, bh, _) = grau(&svg, 1.0);
                assert!(hoch <= h && bw == w.min(if f == "qr" { h } else { w }), "{f}: {bw}×{bh}");
                let c = lesen_grau(&grau, bw, bh);
                assert_eq!(c, Some(Gelesen { format: f, text: wert.into() }), "{f} bei {w} px");
            }
        }
        assert!(!codekarte::abspielbar("ean13", "2401778831053"), "falsche Prüfziffer");
        assert!(!codekarte::abspielbar("code39", "a*b"));
        assert!(!codekarte::abspielbar("qr", " "));
    }

    #[test]
    fn falsche_pruefziffer_wird_nicht_gezeichnet() {
        let svg = codekarte::svg(&muster(Gestaltung::Strich, "ean13", "2401778831053"), false, false);
        let (grau, w, h, _) = grau(&svg, 14.0);
        assert!(lesen_grau(&grau, w, h).is_none());
        assert!(svg.contains("2401778831053"), "Ersatz: Inhalt als Klarschrift");
    }

    #[test]
    fn daten_aus_eintrag() {
        let t = crate::types::builtin_type("customer_card").expect("Typ customer_card").clone();
        let mut values = std::collections::HashMap::new();
        for (k, v) in [("Issuer", "Mustermarkt"), ("Cardholder", "Erika Musterfrau"), ("Customer Number", "2401 7788 3105"), ("Barcode Value", "2401778831052"),
                       ("Barcode Format", "ean13"), ("Brand Color", "purple"), ("Code Design", "barcode"), ("Notes", "Zeile 1\nZeile 2"), ("PIN", "1234")] {
            values.insert(k.to_string(), v.to_string());
        }
        let jetzt = chrono::NaiveDateTime::default();
        let e = crate::vault::Entry { uuid: "u".into(), type_id: t.id.clone(), title: String::new(), values, design: None, attachments: vec![], tags: vec![],
            favorite: false, in_trash: false, created: jetzt, modified: jetzt, moved: None, folder: String::new(), protected: Default::default() };
        let look = crate::doks::Look { base: vec![], text: 0xFFFFFFFF, logo: None };
        let d = codekarte::daten(&e, &t, &look, None, &|k| k.to_string());
        assert_eq!(d.gestaltung, Gestaltung::Strich);
        assert_eq!(d.farbe, 0x6A3FA0);
        assert_eq!(d.kuerzel, "MU");
        assert_eq!(d.hinweise, vec!["Zeile 1".to_string(), "Zeile 2".to_string()]);
        assert!(d.zeilen.iter().all(|(k, _)| k != "PIN"), "PIN nie auf der Karte");
        assert_eq!(codekarte::farbe_von("#0F5E73"), Some(0x0F5E73));
        assert_eq!(codekarte::kuerzel("Turnverein Musterstadt"), "TM");
        let mut m = e.clone();
        m.type_id = "membership".into();
        assert!(!codekarte::hochkant(&m, &t));
        let mut n = e.clone();
        n.values.insert("Code Design".into(), "app".into());
        assert!(codekarte::hochkant(&n, &t));
        // Übernahme eines gelesenen Strichcodes
        let mut neu = e.clone();
        neu.values.remove("Customer Number");
        let k = uebernehmen(&mut neu, &Gelesen { format: "ean8", text: "96385074".into() });
        assert_eq!(neu.get("Barcode Format"), Some("ean8"));
        assert_eq!(neu.get("Customer Number"), Some("96385074"));
        assert!(k.contains(&"Barcode Value".to_string()));
    }

    #[test]
    fn kamerabild_mit_zeilenabstand() {
        let (svg, h) = codekarte::abspiel_svg("ean13", "4006381333931", 640, 400).unwrap();
        let (g, w, hh, _) = grau(&svg, 1.0);
        assert_eq!(hh, h);
        // Zeilen mit Polster (wie viele Kamera-HALs)
        let stride = w + 64;
        let mut y = vec![0u8; (stride * hh) as usize];
        for r in 0..hh as usize { y[r * stride as usize..r * stride as usize + w as usize].copy_from_slice(&g[r * w as usize..(r + 1) * w as usize]); }
        assert_eq!(kamerabild(&y, w, hh, stride).as_deref(), Some("ean13\n4006381333931"));
    }

    /// Vorschaubilder der eingebauten Karten (von Hand):
    /// CARDFOLD_CODE_EINGEBAUT=<Ordner> cargo test codekarte_vorschau -- --ignored --nocapture
    #[test]
    #[ignore]
    fn codekarte_vorschau() {
        let Ok(dir) = std::env::var("CARDFOLD_CODE_EINGEBAUT") else { return };
        std::fs::create_dir_all(&dir).unwrap();
        let png = |rgba: Vec<u8>, w: u32, h: u32| resvg::tiny_skia::Pixmap::from_vec(rgba, resvg::tiny_skia::IntSize::from_wh(w, h).unwrap()).unwrap().encode_png().unwrap();
        let mut bilder = vec![];
        let kunde = Daten { code: "2401778831052".into(), format: "ean13".into(), ..muster(Gestaltung::Kunde, "", "") };
        let kunde_qr = Daten { code: "MM*2401778831052".into(), format: "qr".into(), ..kunde.clone() };
        let verein = Daten { farbe: 0x962B36, einrichtung: "Turnverein Musterstadt".into(), kuerzel: "TM".into(), titel: "Mitgliedsausweis".into(),
            nummer: "0471-2026".into(), nummer_etikett: "Mitgliedsnummer".into(), gueltig: "31.12.2027".into(),
            code: "TVM;MITGLIED;0471-2026;MUSTERFRAU;ERIKA;2027-12-31".into(), format: "qr".into(), gestaltung: Gestaltung::Mitglied,
            zeilen: vec![("Geburtsdatum".into(), "12.08.1984".into()), ("Mitglied seit".into(), "01.03.2019".into()), ("Beitrag".into(), "jährlich".into())],
            hinweise: vec!["Der Ausweis ist nicht übertragbar und bleibt Eigentum des Vereins.".into(), "Gefunden? Bitte zurück an: Turnverein Musterstadt,".into(), "Sportplatzweg 1, 12345 Musterstadt".into()],
            ..muster(Gestaltung::Mitglied, "", "") };
        let app = Daten { gestaltung: Gestaltung::App, titel: "Meine Kundenkarte".into(), ..kunde_qr.clone() };
        let drogerie = Daten { gestaltung: Gestaltung::Strich, farbe: 0x6A3FA0, einrichtung: "Musterdrogerie".into(), kuerzel: "MD".into(),
            nummer: "2904 1234 5678".into(), code: "2904123456781".into(), format: "ean13".into(), ..kunde.clone() };
        let bibliothek = Daten { gestaltung: Gestaltung::Strich, farbe: 0x0F5E73, einrichtung: "Stadtbibliothek Musterstadt".into(), kuerzel: "SM".into(),
            nummer: "BIB-0471-2026".into(), code: "BIB-0471-2026".into(), format: "code128".into(), ..kunde.clone() };
        for (name, k, back, diskret) in [
            ("Kundenkarte Strichcode vorn", &kunde, false, false), ("Kundenkarte QR vorn", &kunde_qr, false, false), ("Kundenkarte hinten", &kunde, true, false),
            ("Kundenkarte Kachel", &kunde_qr, false, true), ("Mitgliedsausweis vorn", &verein, false, false), ("Mitgliedsausweis hinten", &verein, true, false),
            ("Mitgliedsausweis Kachel", &verein, false, true), ("App-Code-Karte vorn", &app, false, false), ("App-Code-Karte hinten", &app, true, false),
            ("App-Code-Karte Kachel", &app, false, true), ("Strichcode-Karte EAN-13 vorn", &drogerie, false, false),
            ("Strichcode-Karte Code 128 vorn", &bibliothek, false, false), ("Strichcode-Karte Kachel", &drogerie, false, true),
        ] {
            let svg = codekarte::svg(k, back, diskret);
            let (g, w, h, rgba) = grau(&svg, 14.0);
            let gelesen = lesen_grau(&g, w, h);
            println!("{name}: {gelesen:?}");
            std::fs::write(format!("{dir}/{name}.png"), png(rgba, w, h)).unwrap();
            bilder.push(name);
        }
        for (name, f, wert) in [("Code abspielen QR", "qr", "MM*2401778831052"), ("Code abspielen EAN-13", "ean13", "2401778831052"), ("Code abspielen Code 39", "code39", "TVM-0471")] {
            let (svg, _) = codekarte::abspiel_svg(f, wert, 1000, 1300).unwrap();
            let (_, w, h, rgba) = grau(&svg, 1.0);
            std::fs::write(format!("{dir}/{name}.png"), png(rgba, w, h)).unwrap();
        }
        assert_eq!(bilder.len(), 13);
    }
}
