//! Eigene Erkennung der maschinenlesbaren Zone (MRZ, ICAO Doc 9303) in reinem Rust – ohne C-Bibliothek,
//! ohne Tesseract, ohne ML Kit. Plattformneutral: PC (Foto oder Scan), Android (Y-Ebene der Kamera)
//! und Browser (wasm) rufen dieselben Funktionen mit einem Graustufenbild auf.
//!
//! Verfahren:
//! 1. Arbeitsbild (höchstens etwa 1400 px) und adaptive Binarisierung über Integralbilder.
//! 2. Zusammenhängende Komponenten (Läufe + Union-Find), daraus Zeichenketten gleicher Höhe und Teilung.
//! 3. Zwei oder drei parallele Ketten gleicher Länge bilden die Zone; Drehung beliebig in 90°-Schritten
//!    und zusätzlich bis etwa ±25°, perspektivische Verzerrung über eine Homographie.
//! 4. Jede Zelle wird aus dem Originalbild (Bildpyramide) in eine Normzelle abgetastet und per
//!    normierter Kreuzkorrelation mit den OCR-B-Glyphen (ISO 1073-2, A–Z, 0–9, <) verglichen.
//!    Aus den gemessenen Zellversätzen wird die Homographie nachgeführt und neu gelesen.
//! 5. Je Feld nur erlaubte Zeichen (Ziffer, Buchstabe, beides), damit lösen sich 0/O, 1/I, 5/S, 8/B, 2/Z.
//!    Ein Treffer zählt nur, wenn alle Prüfziffern samt Gesamtprüfziffer stimmen.
//!
//! Die Glyphen stammen aus der freien OCR-B von Norbert Schwarz in der Fassung von Matthew Skala
//! (siehe data/mrz/OCR-B Lizenz.txt) und liegen als 1-Bit-Muster in data/mrz/OCR-B Glyphen.bin.

use std::sync::OnceLock;

/// Zeichenvorrat der MRZ in der Reihenfolge der Prüfziffernwerte: 0–9, A–Z, „<“ (Wert 0).
pub const ZEICHEN: &[u8; 37] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ<";
const FUELL: usize = 36;

const GLYPHEN: &[u8] = include_bytes!("../data/mrz/OCR-B Glyphen.bin");

fn diagnose() -> bool {
    static D: OnceLock<bool> = OnceLock::new();
    *D.get_or_init(|| std::env::var_os("MRZ_DIAGNOSE").is_some())
}
macro_rules! diag { ($($t:tt)*) => { if diagnose() { eprintln!($($t)*); } } }

// ---- Formate, Felder, Prüfziffern ------------------------------------------------------------

/// Formate nach ICAO 9303: TD1 (Ausweiskarte 3 × 30), TD2 (2 × 36), TD3 (Pass 2 × 44), Visa MRV-A (2 × 44), MRV-B (2 × 36).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MrzFormat { Td1, Td2, Td3, MrvA, MrvB }

impl MrzFormat {
    pub fn zeilen(self) -> usize { if self == MrzFormat::Td1 { 3 } else { 2 } }
    pub fn laenge(self) -> usize {
        match self { MrzFormat::Td1 => 30, MrzFormat::Td2 | MrzFormat::MrvB => 36, MrzFormat::Td3 | MrzFormat::MrvA => 44 }
    }
    pub fn name(self) -> &'static str {
        match self { MrzFormat::Td1 => "TD1", MrzFormat::Td2 => "TD2", MrzFormat::Td3 => "TD3", MrzFormat::MrvA => "MRV-A", MrzFormat::MrvB => "MRV-B" }
    }
}

/// Geparste Felder; Datumsangaben roh als JJMMTT, Füllzeichen entfernt.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MrzFelder {
    pub dokumenttyp: String,
    pub ausstellerstaat: String,
    pub nummer: String,
    pub name: String,
    pub vornamen: String,
    pub staatsangehoerigkeit: String,
    pub geburtsdatum: String,
    pub geschlecht: String,
    pub ablaufdatum: String,
    /// Optionale Daten (TD1: beide Felder, durch „ “ getrennt; TD3: persönliche Nummer).
    pub optionale_daten: String,
}

/// Ergebnis einer Lesung: Zeilen roh, Format, Felder, Lage der Zone im Bild.
#[derive(Clone, Debug)]
pub struct MrzTreffer {
    pub zeilen: Vec<String>,
    pub format: MrzFormat,
    pub felder: MrzFelder,
    /// Schwächste Zeichenübereinstimmung (0…1).
    pub sicherheit: f32,
    /// Knappster Vorsprung der besten vor der zweitbesten Vorlage in Feldern, die die Prüfziffern nicht
    /// vollständig schützen (Namen, Codes, gemischte Felder).
    pub abstand: f32,
    /// Ecken der Zone im Eingabebild: oben links, oben rechts, unten rechts, unten links (Mitte der Randzellen).
    pub ecken: [(f32, f32); 4],
}

fn wert(c: u8) -> u32 {
    match c { b'0'..=b'9' => (c - b'0') as u32, b'A'..=b'Z' => (c - b'A') as u32 + 10, _ => 0 }
}

/// Prüfziffer nach ICAO 9303 (Gewichte 7-3-1), wie `doks::mrz::check`.
pub fn pruefziffer(s: &[u8]) -> u8 {
    const G: [u32; 3] = [7, 3, 1];
    b'0' + (s.iter().enumerate().map(|(i, &c)| wert(c) * G[i % 3]).sum::<u32>() % 10) as u8
}

fn pz_ok(feld: &[u8], ziffer: u8) -> bool { ziffer.is_ascii_digit() && pruefziffer(feld) == ziffer }

fn datum_ok(d: &[u8]) -> bool {
    if d.iter().all(|&c| c == b'<') { return true; }
    if !d.iter().all(u8::is_ascii_digit) { return false; }
    let m = (d[2] - b'0') * 10 + d[3] - b'0';
    let t = (d[4] - b'0') * 10 + d[5] - b'0';
    (1..=12).contains(&m) && (1..=31).contains(&t)
}

/// Prüft alle Prüfziffern einschließlich Gesamtprüfziffer. Monat und Tag werden nicht geprüft:
/// Ältere deutsche Pässe (vor 1990) schreiben Daten als TTMMJJ.
pub fn pruefe(format: MrzFormat, zeilen: &[&str]) -> bool {
    let z: Vec<&[u8]> = zeilen.iter().map(|s| s.as_bytes()).collect();
    if z.len() != format.zeilen() || z.iter().any(|l| l.len() != format.laenge()) { return false; }
    match format {
        MrzFormat::Td1 => {
            let (a, b) = (z[0], z[1]);
            let nummer_ok = if a[14] == b'<' {
                // Lange Nummer: Rest in den optionalen Daten, letzte Stelle vor dem Füllzeichen ist die Prüfziffer.
                let rest: Vec<u8> = a[15..].iter().copied().take_while(|&c| c != b'<').collect();
                rest.len() >= 2 && { let mut nr = a[5..14].to_vec(); nr.extend_from_slice(&rest[..rest.len() - 1]); pz_ok(&nr, rest[rest.len() - 1]) }
            } else { pz_ok(&a[5..14], a[14]) };
            let mut gesamt = a[5..30].to_vec();
            gesamt.extend_from_slice(&b[0..7]);
            gesamt.extend_from_slice(&b[8..15]);
            gesamt.extend_from_slice(&b[18..29]);
            nummer_ok && pz_ok(&b[0..6], b[6]) && pz_ok(&b[8..14], b[14]) && pz_ok(&gesamt, b[29])
        }
        MrzFormat::Td2 | MrzFormat::Td3 | MrzFormat::MrvA | MrzFormat::MrvB => {
            let l = z[1];
            let n = l.len();
            let nummer_ok = if l[9] == b'<' && matches!(format, MrzFormat::Td2 | MrzFormat::MrvB) {
                let rest: Vec<u8> = l[28..n - 1].iter().copied().take_while(|&c| c != b'<').collect();
                rest.len() >= 2 && { let mut nr = l[0..9].to_vec(); nr.extend_from_slice(&rest[..rest.len() - 1]); pz_ok(&nr, rest[rest.len() - 1]) }
            } else { pz_ok(&l[0..9], l[9]) };
            let grund = nummer_ok && pz_ok(&l[13..19], l[19]) && pz_ok(&l[21..27], l[27]);
            match format {
                MrzFormat::Td3 => {
                    let pn_ok = if l[42] == b'<' { l[28..42].iter().all(|&c| c == b'<') } else { pz_ok(&l[28..42], l[42]) };
                    let mut g = l[0..10].to_vec();
                    g.extend_from_slice(&l[13..20]);
                    g.extend_from_slice(&l[21..43]);
                    grund && pn_ok && pz_ok(&g, l[43])
                }
                MrzFormat::Td2 => {
                    let mut g = l[0..10].to_vec();
                    g.extend_from_slice(&l[13..20]);
                    g.extend_from_slice(&l[21..35]);
                    grund && pz_ok(&g, l[35])
                }
                _ => grund,
            }
        }
    }
}

fn ohne_fueller(s: &[u8]) -> String {
    String::from_utf8_lossy(s).trim_matches('<').to_string()
}

fn namen(s: &[u8]) -> (String, String) {
    let t = String::from_utf8_lossy(s).trim_end_matches('<').to_string();
    let (n, v) = match t.find("<<") { Some(i) => (&t[..i], &t[i + 2..]), None => (&t[..], "") };
    let rein = |x: &str| x.split('<').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    (rein(n), rein(v))
}

/// Zerlegt gültige Zeilen in Felder (ohne erneute Prüfung).
pub fn felder(format: MrzFormat, zeilen: &[&str]) -> MrzFelder {
    let z: Vec<&[u8]> = zeilen.iter().map(|s| s.as_bytes()).collect();
    let mut f = MrzFelder::default();
    match format {
        MrzFormat::Td1 => {
            let (a, b, c) = (z[0], z[1], z[2]);
            f.dokumenttyp = ohne_fueller(&a[0..2]);
            f.ausstellerstaat = ohne_fueller(&a[2..5]);
            let opt1;
            if a[14] == b'<' {
                let rest: Vec<u8> = a[15..].iter().copied().take_while(|&c| c != b'<').collect();
                let k = rest.len().saturating_sub(1);
                f.nummer = ohne_fueller(&a[5..14]) + &String::from_utf8_lossy(&rest[..k]);
                opt1 = ohne_fueller(&a[15 + rest.len()..30]);
            } else {
                f.nummer = ohne_fueller(&a[5..14]);
                opt1 = ohne_fueller(&a[15..30]);
            }
            f.geburtsdatum = String::from_utf8_lossy(&b[0..6]).into();
            f.geschlecht = ohne_fueller(&b[7..8]);
            f.ablaufdatum = String::from_utf8_lossy(&b[8..14]).into();
            f.staatsangehoerigkeit = ohne_fueller(&b[15..18]);
            let opt2 = ohne_fueller(&b[18..29]);
            f.optionale_daten = [opt1, opt2].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
            (f.name, f.vornamen) = namen(c);
        }
        _ => {
            let (a, l) = (z[0], z[1]);
            let n = l.len();
            f.dokumenttyp = ohne_fueller(&a[0..2]);
            f.ausstellerstaat = ohne_fueller(&a[2..5]);
            (f.name, f.vornamen) = namen(&a[5..]);
            f.staatsangehoerigkeit = ohne_fueller(&l[10..13]);
            f.geburtsdatum = String::from_utf8_lossy(&l[13..19]).into();
            f.geschlecht = ohne_fueller(&l[20..21]);
            f.ablaufdatum = String::from_utf8_lossy(&l[21..27]).into();
            let opt_ende = match format { MrzFormat::Td3 => 42, MrzFormat::Td2 => 35, _ => n };
            if l[9] == b'<' && matches!(format, MrzFormat::Td2 | MrzFormat::MrvB) {
                let rest: Vec<u8> = l[28..opt_ende].iter().copied().take_while(|&c| c != b'<').collect();
                let k = rest.len().saturating_sub(1);
                f.nummer = ohne_fueller(&l[0..9]) + &String::from_utf8_lossy(&rest[..k]);
                f.optionale_daten = ohne_fueller(&l[28 + rest.len()..opt_ende]);
            } else {
                f.nummer = ohne_fueller(&l[0..9]);
                f.optionale_daten = ohne_fueller(&l[28..opt_ende]);
            }
        }
    }
    f
}

/// JJMMTT → TT.MM.JJJJ. Ablaufdaten liegen in 2000–2099, Geburtsdaten höchstens im laufenden Jahr.
pub fn datum_lesbar(jjmmtt: &str, ablauf: bool, aktuelles_jahr: u32) -> Option<String> {
    let b = jjmmtt.as_bytes();
    if b.len() != 6 || !datum_ok(b) || !b.iter().all(u8::is_ascii_digit) { return None; }
    let jj: u32 = jjmmtt[0..2].parse().ok()?;
    let jahr = if ablauf || 2000 + jj <= aktuelles_jahr { 2000 + jj } else { 1900 + jj };
    Some(format!("{}.{}.{jahr}", &jjmmtt[4..6], &jjmmtt[2..4]))
}

/// Editorfelder aus den MRZ-Feldern: (Schlüssel, Wert). Datum als TT.MM.JJJJ, Geschlecht W/M/X; „<“ (keine Angabe,
/// z. B. beim deutschen Personalausweis) bleibt leer und überschreibt nichts. Gemeinsam für Handy und PC
/// (Übernahme aus MRZ und Chip).
#[allow(dead_code)]
pub fn mrz_werte(f: &MrzFelder, format: MrzFormat, jahr: u32) -> Vec<(&'static str, String)> {
    let staat = |c: &str| c.trim_matches('<').trim().to_string();
    let mut v: Vec<(&'static str, String)> = vec![
        ("Document Number", f.nummer.trim().to_string()),
        ("Surname", f.name.trim().to_string()),
        ("Given Names", f.vornamen.trim().to_string()),
        ("Issuing State", staat(&f.ausstellerstaat)),
        ("Nationality", staat(&f.staatsangehoerigkeit)),
        ("MRZ Type", f.dokumenttyp.trim().to_string()),
    ];
    if let Some(d) = datum_lesbar(&f.geburtsdatum, false, jahr) { v.push(("Date of Birth", d)); }
    v.push(("Sex", geschlecht(&f.geschlecht).to_string()));
    if let Some(d) = datum_lesbar(&f.ablaufdatum, true, jahr) { v.push(("Expiry Date", d)); }
    if format == MrzFormat::Td3 { v.push(("Personal Number", f.optionale_daten.trim().to_string())); }
    v.retain(|(_, w)| !w.is_empty());
    v
}

/// Geschlecht der MRZ als Feldwert: F → W, M → M, X → X (divers bzw. unbestimmt), „<“ → leer (keine Angabe).
#[allow(dead_code)]
pub fn geschlecht(mrz: &str) -> &'static str {
    match mrz { "F" => "W", "M" => "M", "X" => "X", _ => "" }
}

/// Format aus Zeilenzahl, Länge und erstem Zeichen; `None`, wenn die Prüfziffern nicht stimmen.
#[allow(dead_code)]
pub fn format_von(zeilen: &[String]) -> Option<MrzFormat> {
    let n = zeilen.first()?.len();
    if zeilen.iter().any(|z| z.len() != n) { return None; }
    let visum = zeilen[0].starts_with('V');
    let f = match (zeilen.len(), n) {
        (3, 30) => MrzFormat::Td1,
        (2, 44) => if visum { MrzFormat::MrvA } else { MrzFormat::Td3 },
        (2, 36) => if visum { MrzFormat::MrvB } else { MrzFormat::Td2 },
        _ => return None,
    };
    let refs: Vec<&str> = zeilen.iter().map(String::as_str).collect();
    pruefe(f, &refs).then_some(f)
}

// Zeichenklassen je Position: A Buchstabe/<, Z Ziffer, D Datum (Ziffer/<), X alles, C Prüfziffer oder <, S Geschlecht.
fn maske(format: MrzFormat) -> Vec<&'static [u8]> {
    match format {
        MrzFormat::Td1 => vec![b"AAAAAXXXXXXXXXCXXXXXXXXXXXXXXX", b"DDDDDDZSDDDDDDZAAAXXXXXXXXXXXZ", b"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"],
        MrzFormat::Td3 => vec![b"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA", b"XXXXXXXXXZAAADDDDDDZSDDDDDDZXXXXXXXXXXXXXXCZ"],
        MrzFormat::MrvA => vec![b"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA", b"XXXXXXXXXCAAADDDDDDZSDDDDDDZXXXXXXXXXXXXXXXX"],
        MrzFormat::Td2 => vec![b"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA", b"XXXXXXXXXCAAADDDDDDZSDDDDDDZXXXXXXXZ"],
        MrzFormat::MrvB => vec![b"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA", b"XXXXXXXXXCAAADDDDDDZSDDDDDDZXXXXXXXX"],
    }
}

fn erlaubt(klasse: u8, k: usize) -> bool {
    match klasse {
        b'A' => k >= 10,
        b'Z' => k < 10,
        b'D' | b'C' => k < 10 || k == FUELL,
        b'S' => matches!(ZEICHEN[k], b'M' | b'F' | b'X' | b'<'),
        _ => true,
    }
}

// ---- Glyphenmuster ---------------------------------------------------------------------------

/// Normzelle: Breite = Teilung, Höhe mit Rand; Versalmitte in Zeile `MITTE`.
struct Muster {
    tw: usize,
    th: usize,
    versal: f32,
    /// je Zeichen mehrere Strichstärken, nullmittelwertig und auf Länge 1 normiert
    vorlagen: Vec<(usize, Vec<f32>)>,
}

fn muster() -> &'static Muster {
    static M: OnceLock<Muster> = OnceLock::new();
    M.get_or_init(|| {
        let g = GLYPHEN;
        assert!(&g[0..4] == b"MRZG", "Glyphendaten");
        let (hw, hh, f) = (g[5] as usize, g[6] as usize, g[7] as usize);
        let (cap_o, cap_u) = (g[8] as usize, g[9] as usize);
        let bytes = (hw * hh).div_ceil(8);
        let (tw, th) = (hw / f, hh / f);
        assert_eq!(tw, TW, "Glyphenbreite");
        let mut vorlagen = Vec::new();
        for k in 0..37 {
            let d = &g[10 + k * bytes..10 + (k + 1) * bytes];
            let bit: Vec<bool> = (0..hw * hh).map(|i| d[i / 8] >> (7 - i % 8) & 1 == 1).collect();
            // Varianten: normal, fett, dünn, weich (Unschärfe σ = 1 und 1,8 Normpixel)
            for (staerke, sigma) in VARIANTEN {
                let b2 = morph(&bit, hw, hh, staerke);
                let mut v = vec![0f32; tw * th];
                for y in 0..hh { for x in 0..hw { if b2[y * hw + x] { v[(y / f) * tw + x / f] += 1.0; } } }
                if sigma > 0.0 { weich(&mut v, tw, th, sigma); }
                normiere(&mut v);
                vorlagen.push((k, v));
            }
        }
        Muster { tw, th, versal: (cap_u - cap_o) as f32 / f as f32, vorlagen }
    })
}

const VARIANTEN: [(i32, f32); 5] = [(0, 0.0), (1, 0.0), (-1, 0.0), (0, 1.0), (0, 1.8)];

/// Gaußsche Unschärfe (getrennt, Rand fortgesetzt).
fn weich(v: &mut [f32], w: usize, h: usize, sigma: f32) {
    let r = (sigma * 2.5).ceil() as i32;
    let k: Vec<f32> = (-r..=r).map(|i| (-(i * i) as f32 / (2.0 * sigma * sigma)).exp()).collect();
    let s: f32 = k.iter().sum();
    let mut t = vec![0f32; v.len()];
    for y in 0..h as i32 { for x in 0..w as i32 {
        t[(y * w as i32 + x) as usize] = (-r..=r).map(|i| v[(y * w as i32 + (x + i).clamp(0, w as i32 - 1)) as usize] * k[(i + r) as usize]).sum::<f32>() / s;
    } }
    for y in 0..h as i32 { for x in 0..w as i32 {
        v[(y * w as i32 + x) as usize] = (-r..=r).map(|i| t[((y + i).clamp(0, h as i32 - 1) * w as i32 + x) as usize] * k[(i + r) as usize]).sum::<f32>() / s;
    } }
}

fn morph(b: &[bool], w: usize, h: usize, s: i32) -> Vec<bool> {
    if s == 0 { return b.to_vec(); }
    let mut o = b.to_vec();
    for y in 0..h {
        for x in 0..w {
            let mut alle = true;
            let mut eins = false;
            for (dx, dy) in [(0i32, 0i32), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                let (xx, yy) = (x as i32 + dx, y as i32 + dy);
                let v = xx >= 0 && yy >= 0 && (xx as usize) < w && (yy as usize) < h && b[yy as usize * w + xx as usize];
                alle &= v;
                eins |= v;
            }
            o[y * w + x] = if s > 0 { eins } else { alle };
        }
    }
    o
}

fn normiere(v: &mut [f32]) {
    let m = v.iter().sum::<f32>() / v.len() as f32;
    v.iter_mut().for_each(|x| *x -= m);
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-6);
    v.iter_mut().for_each(|x| *x /= n);
}

// ---- Bilder ----------------------------------------------------------------------------------

#[derive(Clone)]
struct Bild { w: usize, h: usize, px: Vec<u8> }

impl Bild {
    fn aus(grau: &[u8], w: usize, h: usize, stride: usize) -> Option<Bild> {
        if w < 16 || h < 16 || stride < w || grau.len() < stride * (h - 1) + w { return None; }
        let mut px = Vec::with_capacity(w * h);
        for y in 0..h { px.extend_from_slice(&grau[y * stride..y * stride + w]); }
        Some(Bild { w, h, px })
    }

    fn verkleinert(&self, f: usize) -> Bild {
        if f <= 1 { return self.clone(); }
        let (w, h) = (self.w / f, self.h / f);
        let mut px = vec![0u8; w * h];
        let n = (f * f) as u32;
        for y in 0..h {
            for x in 0..w {
                let mut s = 0u32;
                for yy in 0..f { let r = (y * f + yy) * self.w + x * f; for xx in 0..f { s += self.px[r + xx] as u32; } }
                px[y * w + x] = (s / n) as u8;
            }
        }
        Bild { w, h, px }
    }

    #[inline]
    fn bilinear(&self, x: f32, y: f32) -> f32 {
        let x = x.clamp(0.0, (self.w - 1) as f32);
        let y = y.clamp(0.0, (self.h - 1) as f32);
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let p = |xx: usize, yy: usize| self.px[yy * self.w + xx] as f32;
        let o = p(x0, y0) + (p(x1, y0) - p(x0, y0)) * fx;
        let u = p(x0, y1) + (p(x1, y1) - p(x0, y1)) * fx;
        o + (u - o) * fy
    }
}

/// Originalbild mit nachgeladenen Pyramidenstufen (jeweils halbe Größe).
struct Pyramide { stufen: Vec<Bild> }

impl Pyramide {
    fn stufe(&mut self, l: usize) -> &Bild {
        while self.stufen.len() <= l {
            let b = self.stufen.last().unwrap();
            if b.w < 32 || b.h < 32 { break; }
            let n = b.verkleinert(2);
            self.stufen.push(n);
        }
        &self.stufen[l.min(self.stufen.len() - 1)]
    }
}

/// Dunkle Pixel: deutlich dunkler als das örtliche Mittel (Fenster ≈ 1/12 der kurzen Seite).
fn binarisiere(b: &Bild) -> Vec<bool> {
    let (w, h) = (b.w, b.h);
    let mut ii = vec![0u32; (w + 1) * (h + 1)];
    for y in 0..h {
        let mut zeile = 0u32;
        for x in 0..w {
            zeile += b.px[y * w + x] as u32;
            ii[(y + 1) * (w + 1) + x + 1] = ii[y * (w + 1) + x + 1] + zeile;
        }
    }
    let r = (w.min(h) / 24).clamp(7, 60);
    let mut aus = vec![false; w * h];
    for y in 0..h {
        let (y0, y1) = (y.saturating_sub(r), (y + r + 1).min(h));
        for x in 0..w {
            let (x0, x1) = (x.saturating_sub(r), (x + r + 1).min(w));
            let s = ii[y1 * (w + 1) + x1] + ii[y0 * (w + 1) + x0] - ii[y0 * (w + 1) + x1] - ii[y1 * (w + 1) + x0];
            let n = ((y1 - y0) * (x1 - x0)) as f32;
            let m = s as f32 / n;
            let p = b.px[y * w + x] as f32;
            aus[y * w + x] = m - p > (0.12 * m).max(12.0);
        }
    }
    aus
}

#[derive(Clone, Copy, Debug)]
struct Komp { x0: i32, y0: i32, x1: i32, y1: i32, n: u32 }

impl Komp {
    fn w(&self) -> f32 { (self.x1 - self.x0 + 1) as f32 }
    fn h(&self) -> f32 { (self.y1 - self.y0 + 1) as f32 }
    fn cx(&self) -> f32 { (self.x0 + self.x1) as f32 * 0.5 }
    fn cy(&self) -> f32 { (self.y0 + self.y1) as f32 * 0.5 }
}

fn wurzel(p: &mut [u32], mut i: u32) -> u32 {
    while p[i as usize] != i { p[i as usize] = p[p[i as usize] as usize]; i = p[i as usize]; }
    i
}

/// Zusammenhängende Komponenten (8er-Nachbarschaft) über Läufe.
fn komponenten(bin: &[bool], w: usize, h: usize) -> Vec<Komp> {
    let mut laeufe: Vec<(u32, u32, u32)> = Vec::new(); // (y, x0, x1 exklusiv)
    let mut zeilenstart = vec![0usize; h + 1];
    for y in 0..h {
        zeilenstart[y] = laeufe.len();
        let r = &bin[y * w..(y + 1) * w];
        let mut x = 0;
        while x < w {
            if r[x] {
                let s = x;
                while x < w && r[x] { x += 1; }
                laeufe.push((y as u32, s as u32, x as u32));
            } else { x += 1; }
        }
    }
    zeilenstart[h] = laeufe.len();
    let mut p: Vec<u32> = (0..laeufe.len() as u32).collect();
    for y in 1..h {
        let (a0, a1) = (zeilenstart[y - 1], zeilenstart[y]);
        let (b0, b1) = (zeilenstart[y], zeilenstart[y + 1]);
        let mut i = a0;
        for j in b0..b1 {
            let (_, s, e) = laeufe[j];
            while i < a1 && laeufe[i].2 + 1 <= s { i += 1; }
            let mut k = i;
            while k < a1 && laeufe[k].1 <= e {
                let (ra, rb) = (wurzel(&mut p, k as u32), wurzel(&mut p, j as u32));
                if ra != rb { p[ra.max(rb) as usize] = ra.min(rb); }
                k += 1;
            }
        }
    }
    let mut index = vec![u32::MAX; laeufe.len()];
    let mut komps: Vec<Komp> = Vec::new();
    for j in 0..laeufe.len() {
        let r = wurzel(&mut p, j as u32) as usize;
        let (y, s, e) = laeufe[j];
        if index[r] == u32::MAX {
            index[r] = komps.len() as u32;
            komps.push(Komp { x0: s as i32, y0: y as i32, x1: e as i32 - 1, y1: y as i32, n: 0 });
        }
        let k = &mut komps[index[r] as usize];
        k.x0 = k.x0.min(s as i32);
        k.x1 = k.x1.max(e as i32 - 1);
        k.y1 = k.y1.max(y as i32);
        k.n += e - s;
    }
    komps
}

// ---- Zeilen und Zone -------------------------------------------------------------------------

/// Zeichenkette auf einer Geraden: p(t) = t·d + c·n.
#[derive(Clone, Debug)]
struct Zeile {
    d: (f32, f32),
    n: (f32, f32),
    c: f32,
    versal: f32,
    teilung: f32,
    t0: f32,
    t1: f32,
    glieder: Vec<usize>,
}

impl Zeile {
    fn punkt(&self, t: f32) -> (f32, f32) { (t * self.d.0 + self.c * self.n.0, t * self.d.1 + self.c * self.n.1) }
}

fn median(v: &mut [f32]) -> f32 {
    if v.is_empty() { return 0.0; }
    v.sort_by(|a, b| a.total_cmp(b));
    v[v.len() / 2]
}

fn quantil(v: &mut [f32], q: f32) -> f32 {
    if v.is_empty() { return 0.0; }
    v.sort_by(|a, b| a.total_cmp(b));
    v[((v.len() - 1) as f32 * q).round() as usize]
}

/// Gerade durch die Zentren (y über x, Ausreißer werden einmal entfernt).
fn passe_zeile(k: &[Komp], glieder: &[usize]) -> Option<Zeile> {
    let mut idx: Vec<usize> = glieder.to_vec();
    let mut hs: Vec<f32> = idx.iter().map(|&i| k[i].h()).collect();
    let mut versal = quantil(&mut hs, 0.75);
    let mut gerade = (0f32, 0f32);
    for runde in 0..2 {
        let n = idx.len() as f32;
        if n < 3.0 { return None; }
        let (sx, sy) = idx.iter().fold((0f32, 0f32), |a, &i| (a.0 + k[i].cx(), a.1 + k[i].cy()));
        let (mx, my) = (sx / n, sy / n);
        let (mut sxx, mut sxy) = (0f32, 0f32);
        for &i in &idx { let dx = k[i].cx() - mx; sxx += dx * dx; sxy += dx * (k[i].cy() - my); }
        if sxx <= 0.0 { return None; }
        let b = sxy / sxx;
        gerade = (my - b * mx, b);
        if runde == 0 {
            idx.retain(|&i| (k[i].cy() - (gerade.0 + gerade.1 * k[i].cx())).abs() < 0.3 * versal);
        }
    }
    let (a, b) = gerade;
    let l = (1.0 + b * b).sqrt();
    let d = (1.0 / l, b / l);
    let n = (-b / l, 1.0 / l);
    let c = a / l; // Punkt (0, a) liegt auf der Geraden: n·(0,a) = a/l
    // Versalhöhe ohne den Zuwachs des Umrisses durch die Drehung: h' = W·|sin θ| + H·cos θ, w' = W·cos θ + H·|sin θ|
    let (cs, sn) = (d.0, d.1.abs());
    if sn > 0.02 {
        let mut hs: Vec<f32> = glieder.iter().map(|&i| ((k[i].h() * cs - k[i].w() * sn) / (cs * cs - sn * sn)).max(0.5 * k[i].h())).collect();
        versal = quantil(&mut hs, 0.75);
    }
    let mut ts: Vec<f32> = glieder.iter().map(|&i| k[i].cx() * d.0 + k[i].cy() * d.1).collect();
    ts.sort_by(|x, y| x.total_cmp(y));
    let mut abst: Vec<f32> = ts.windows(2).map(|w| w[1] - w[0]).collect();
    let teilung = median(&mut abst);
    Some(Zeile { d, n, c, versal, teilung, t0: ts[0], t1: *ts.last().unwrap(), glieder: glieder.to_vec() })
}

/// Projektion eines Rechtecks auf die Zeilenrichtung.
fn t_bereich(k: &Komp, z: &Zeile) -> (f32, f32) {
    let mut lo = f32::MAX;
    let mut hi = f32::MIN;
    for (x, y) in [(k.x0, k.y0), (k.x1 + 1, k.y0), (k.x0, k.y1 + 1), (k.x1 + 1, k.y1 + 1)] {
        let t = x as f32 * z.d.0 + y as f32 * z.d.1;
        lo = lo.min(t);
        hi = hi.max(t);
    }
    (lo, hi)
}

fn finde_zeilen(k: &[Komp], bild_h: usize) -> Vec<Zeile> {
    // Kandidaten: zeichengroße Komponenten
    let kand: Vec<usize> = (0..k.len()).filter(|&i| {
        let (w, h) = (k[i].w(), k[i].h());
        h >= 6.0 && h <= bild_h as f32 / 4.0 && w <= 1.6 * h + 2.0 && k[i].n >= 8
    }).collect();
    let mut ord = kand.clone();
    ord.sort_by(|&a, &b| k[a].cx().total_cmp(&k[b].cx()));
    let pos: Vec<f32> = ord.iter().map(|&i| k[i].cx()).collect();
    let mut rechts = vec![usize::MAX; k.len()];
    let mut links_kosten = vec![f32::MAX; k.len()];
    let mut links = vec![usize::MAX; k.len()];
    for (oi, &i) in ord.iter().enumerate() {
        let a = &k[i];
        let mut best = (f32::MAX, usize::MAX);
        let grenze = a.cx() + 6.0 * a.h();
        let mut oj = oi + 1;
        while oj < ord.len() && pos[oj] <= grenze {
            let j = ord[oj];
            oj += 1;
            let b = &k[j];
            let (hm, hn) = (a.h().max(b.h()), a.h().min(b.h()));
            if hn < 0.4 * hm { continue; }
            let dx = b.cx() - a.cx();
            let dy = b.cy() - a.cy();
            if dx < 0.3 * hm || dx > 2.2 * hm || dy.abs() > 0.47 * dx { continue; }
            if b.w() > 1.6 * hm + 2.0 || a.w() > 1.6 * hm + 2.0 { continue; }
            if b.y0 > a.y1 || a.y0 > b.y1 { continue; }
            let kosten = dx + 3.0 * dy.abs();
            if kosten < best.0 { best = (kosten, j); }
        }
        if best.1 != usize::MAX {
            rechts[i] = best.1;
            if best.0 < links_kosten[best.1] { links_kosten[best.1] = best.0; links[best.1] = i; }
        }
    }
    // Ketten aus gegenseitig besten Nachbarn
    let mut zeilen = Vec::new();
    for &i in &ord {
        let anfang = links[i] == usize::MAX || rechts[links[i]] != i;
        if !anfang { continue; }
        let mut kette = vec![i];
        let mut j = i;
        while rechts[j] != usize::MAX && links[rechts[j]] == j { j = rechts[j]; kette.push(j); }
        if kette.len() >= 6 { if let Some(z) = passe_zeile(k, &kette) { zeilen.push(z); } }
    }
    // Unterbrochene Ketten auf derselben Geraden zusammenfügen
    zeilen.sort_by(|a, b| a.t0.total_cmp(&b.t0));
    let mut geaendert = true;
    while geaendert {
        geaendert = false;
        'aussen: for a in 0..zeilen.len() {
            for b in 0..zeilen.len() {
                if a == b { continue; }
                let (za, zb) = (&zeilen[a], &zeilen[b]);
                let r = za.versal / zb.versal;
                if !(0.75..1.34).contains(&r) { continue; }
                if (za.d.0 * zb.d.1 - za.d.1 * zb.d.0).abs() > 0.06 { continue; }
                let p = k[zb.glieder[0]];
                let abstand = (p.cx() * za.n.0 + p.cy() * za.n.1 - za.c).abs();
                if abstand > 0.3 * za.versal { continue; }
                let tb0 = p.cx() * za.d.0 + p.cy() * za.d.1;
                let luecke = tb0 - za.t1;
                if luecke < 0.4 * za.teilung || luecke > 8.0 * za.teilung { continue; }
                let mut g = za.glieder.clone();
                g.extend_from_slice(&zb.glieder);
                if let Some(z) = passe_zeile(k, &g) {
                    let (a2, b2) = (a.min(b), a.max(b));
                    zeilen.remove(b2);
                    zeilen.remove(a2);
                    zeilen.push(z);
                    zeilen.sort_by(|x, y| x.t0.total_cmp(&y.t0));
                    geaendert = true;
                    break 'aussen;
                }
            }
        }
    }
    zeilen.retain(|z| z.glieder.len() >= 10);
    // Ausdehnung: alle passenden Komponenten auf der Geraden (auch verschmolzene „<<<“) mit Lücken < 1,8 Teilungen
    for z in zeilen.iter_mut() {
        let mut nahe: Vec<(f32, f32)> = k.iter().filter(|q| {
            let h = q.h();
            h >= 0.45 * z.versal && h <= 1.5 * z.versal && q.n as f32 >= 0.06 * z.versal * z.versal
                && (q.cx() * z.n.0 + q.cy() * z.n.1 - z.c).abs() < 0.25 * z.versal
        }).map(|q| t_bereich(q, z)).collect();
        nahe.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for &g in &z.glieder { let (a, b) = t_bereich(&k[g], z); lo = lo.min(a); hi = hi.max(b); }
        let luecke = 1.8 * z.teilung;
        loop {
            let mut neu = false;
            for &(a, b) in &nahe {
                if b < lo && b >= lo - luecke { lo = a.min(lo); neu = true; }
                else if a < lo && b >= lo { lo = a; neu = true; }
                if a > hi && a <= hi + luecke { hi = b.max(hi); neu = true; }
                else if b > hi && a <= hi { hi = b; neu = true; }
            }
            if !neu { break; }
        }
        z.t0 = lo;
        z.t1 = hi;
    }
    zeilen
}

/// Halbe mittlere Glyphenbreite in Teilungen (Abstand Tintenrand → Zellmitte).
const RAND: f32 = 0.36;

fn zeichenzahl(z: &Zeile) -> f32 { (z.t1 - z.t0 - 2.0 * RAND * z.teilung) / z.teilung + 1.0 }

#[derive(Clone, Debug)]
struct Zone { zeilen: Vec<Zeile>, n: usize }

fn finde_zonen(zeilen: &[Zeile]) -> Vec<(f32, Zone)> {
    let mut ord: Vec<usize> = (0..zeilen.len()).collect();
    ord.sort_by(|&a, &b| zeilen[a].c.total_cmp(&zeilen[b].c));
    let passt = |a: &Zeile, b: &Zeile| -> bool {
        let r = a.versal / b.versal;
        if !(0.75..1.34).contains(&r) { return false; }
        if (a.d.0 * b.d.1 - a.d.1 * b.d.0).abs() > 0.07 { return false; }
        let abst = b.c - a.c;
        if abst < 1.05 * a.versal || abst > 2.8 * a.versal { return false; }
        let tp = a.teilung.max(b.teilung);
        (a.t0 - b.t0).abs() < 3.0 * tp && (zeichenzahl(a) - zeichenzahl(b)).abs() < 5.0
    };
    let mut zonen = Vec::new();
    for (oi, &i) in ord.iter().enumerate() {
        for &j in &ord[oi + 1..] {
            if !passt(&zeilen[i], &zeilen[j]) { continue; }
            let n2 = (zeichenzahl(&zeilen[i]) + zeichenzahl(&zeilen[j])) / 2.0;
            // dritte Zeile → TD1
            for &k in &ord[oi + 1..] {
                if k == j || !passt(&zeilen[j], &zeilen[k]) { continue; }
                let n3 = (n2 * 2.0 + zeichenzahl(&zeilen[k])) / 3.0;
                if (n3 - 30.0).abs() < 4.5 {
                    zonen.push(((n3 - 30.0).abs(), Zone { zeilen: vec![zeilen[i].clone(), zeilen[j].clone(), zeilen[k].clone()], n: 30 }));
                }
            }
            for n in [36usize, 44] {
                let fehler = (n2 - n as f32).abs();
                if fehler < 5.0 { zonen.push((fehler + 0.5, Zone { zeilen: vec![zeilen[i].clone(), zeilen[j].clone()], n })); }
            }
        }
    }
    zonen.sort_by(|a, b| a.0.total_cmp(&b.0));
    zonen
}

// ---- Homographie -----------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
struct Homographie([f64; 9]);

impl Homographie {
    #[inline]
    fn abbilden(&self, u: f32, v: f32) -> (f32, f32) {
        let h = &self.0;
        let (u, v) = (u as f64, v as f64);
        let w = h[6] * u + h[7] * v + h[8];
        (((h[0] * u + h[1] * v + h[2]) / w) as f32, ((h[3] * u + h[4] * v + h[5]) / w) as f32)
    }

    /// Kleinste Quadrate (DLT mit h33 = 1) nach Normierung beider Punktmengen.
    fn aus_punkten(paare: &[((f32, f32), (f32, f32))]) -> Option<Homographie> {
        if paare.len() < 4 { return None; }
        let norm = |p: &mut dyn Iterator<Item = (f64, f64)>| -> [f64; 3] {
            let v: Vec<(f64, f64)> = p.collect();
            let n = v.len() as f64;
            let (mx, my) = v.iter().fold((0.0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1));
            let (mx, my) = (mx / n, my / n);
            let s = v.iter().map(|q| ((q.0 - mx).powi(2) + (q.1 - my).powi(2)).sqrt()).sum::<f64>() / n;
            let s = if s > 1e-9 { std::f64::consts::SQRT_2 / s } else { 1.0 };
            [s, -s * mx, -s * my]
        };
        let nu = norm(&mut paare.iter().map(|p| (p.0.0 as f64, p.0.1 as f64)));
        let nx = norm(&mut paare.iter().map(|p| (p.1.0 as f64, p.1.1 as f64)));
        let mut a = [[0f64; 9]; 8];
        for &((u, v), (x, y)) in paare {
            let (u, v) = (nu[0] * u as f64 + nu[1], nu[0] * v as f64 + nu[2]);
            let (x, y) = (nx[0] * x as f64 + nx[1], nx[0] * y as f64 + nx[2]);
            for (zeile, ziel) in [([u, v, 1.0, 0.0, 0.0, 0.0, -u * x, -v * x], x), ([0.0, 0.0, 0.0, u, v, 1.0, -u * y, -v * y], y)] {
                for r in 0..8 {
                    for c in 0..8 { a[r][c] += zeile[r] * zeile[c]; }
                    a[r][8] += zeile[r] * ziel;
                }
            }
        }
        // Gauß mit Spaltenpivot
        for c in 0..8 {
            let p = (c..8).max_by(|&i, &j| a[i][c].abs().total_cmp(&a[j][c].abs()))?;
            if a[p][c].abs() < 1e-12 { return None; }
            a.swap(c, p);
            for r in 0..8 {
                if r != c {
                    let f = a[r][c] / a[c][c];
                    for k in c..9 { a[r][k] -= f * a[c][k]; }
                }
            }
        }
        let h: Vec<f64> = (0..8).map(|i| a[i][8] / a[i][i]).collect();
        let hn = [h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7], 1.0];
        // H = Tx⁻¹ · Hn · Tu
        let tu = [nu[0], 0.0, nu[1], 0.0, nu[0], nu[2], 0.0, 0.0, 1.0];
        let s = nx[0];
        let txi = [1.0 / s, 0.0, -nx[1] / s, 0.0, 1.0 / s, -nx[2] / s, 0.0, 0.0, 1.0];
        let m = mul(&txi, &mul(&hn, &tu));
        if !m.iter().all(|x| x.is_finite()) || m[8].abs() < 1e-15 { return None; }
        Some(Homographie(m))
    }
}

fn mul(a: &[f64; 9], b: &[f64; 9]) -> [f64; 9] {
    let mut c = [0f64; 9];
    for r in 0..3 { for k in 0..3 { c[r * 3 + k] = (0..3).map(|j| a[r * 3 + j] * b[j * 3 + k]).sum(); } }
    c
}

// ---- Zellen lesen ----------------------------------------------------------------------------

/// Ergebnis einer Zone in einem Bild: je Zelle die beste Übereinstimmung je Zeichen.
#[derive(Clone)]
struct Lesung {
    zeilen: usize,
    n: usize,
    werte: Vec<[f32; 37]>,
    versatz: Vec<(f32, f32, f32)>, // (dx, dy, Güte) der besten Vorlage in Normzellen-Pixeln
    h: Homographie,
    ls: f32,
}

struct Leser<'a> { pyr: &'a mut Pyramide, skala: f32 }

const SUCHE: usize = 3;
/// Breite der Normzelle in Pixeln (= Teilung); die Glyphendaten sind 48 = 3 · 16 Pixel breit.
const TW: usize = 16;

impl Leser<'_> {
    /// Liest alle Zellen; `suche` = Verschiebebereich in Normpixeln, `alle` = alle Strichstärken.
    fn lies(&mut self, h: &Homographie, zeilen: usize, n: usize, ls: f32, suche: usize, alle: bool) -> Lesung {
        self.lies_teil(h, zeilen, n, ls, suche, alle, 1)
    }

    /// Wie `lies`, aber nur jede `jede`-te Zelle (für die Höhensuche).
    fn lies_teil(&mut self, h: &Homographie, zeilen: usize, n: usize, ls: f32, suche: usize, alle: bool, jede: usize) -> Lesung {
        let m = muster();
        let (tw, th) = (m.tw, m.th);
        let (pw, ph) = (tw + 2 * SUCHE, th + 2 * SUCHE);
        // Pyramidenstufe: Normpixel ≈ Bildpixel
        let mut stufe = 0usize;
        let mut s = self.skala;
        while s > 1.45 { s /= 2.0; stufe += 1; }
        let f = (1usize << stufe) as f32;
        let bild: &Bild = self.pyr.stufe(stufe);
        let mut werte = Vec::with_capacity(zeilen * n);
        let mut versatz = Vec::with_capacity(zeilen * n);
        let mut patch = vec![0f32; pw * ph];
        let mut si = vec![0f32; (pw + 1) * (ph + 1)];
        let mut sq = vec![0f32; (pw + 1) * (ph + 1)];
        let nn = (tw * th) as f32;
        for zi in 0..zeilen {
            for ci in 0..n {
                let (cx, cy) = ((ci as f32 + 0.5) * tw as f32, zi as f32 * ls);
                let (u0, v0) = (cx - tw as f32 / 2.0 - SUCHE as f32, cy - th as f32 / 2.0 - SUCHE as f32);
                // Zelle ausgelassen oder (teilweise) außerhalb des Bildes: keine Aussage
                let draussen = [(u0, v0), (u0 + pw as f32, v0), (u0, v0 + ph as f32), (u0 + pw as f32, v0 + ph as f32)].iter().any(|&(u, v)| {
                    let (x, y) = h.abbilden(u, v);
                    !(x >= -0.5 && y >= -0.5 && x <= bild.w as f32 * f - 0.5 && y <= bild.h as f32 * f - 0.5)
                });
                if draussen || (zi * n + ci) % jede != 0 {
                    werte.push([-1f32; 37]);
                    versatz.push((0.0, 0.0, -1.0));
                    continue;
                }
                for py in 0..ph {
                    for px in 0..pw {
                        let (x, y) = h.abbilden(u0 + px as f32 + 0.5, v0 + py as f32 + 0.5);
                        patch[py * pw + px] = 255.0 - bild.bilinear((x + 0.5) / f - 0.5, (y + 0.5) / f - 0.5);
                    }
                }
                for py in 0..ph {
                    let (mut a, mut b) = (0f32, 0f32);
                    for px in 0..pw {
                        let v = patch[py * pw + px];
                        a += v;
                        b += v * v;
                        si[(py + 1) * (pw + 1) + px + 1] = si[py * (pw + 1) + px + 1] + a;
                        sq[(py + 1) * (pw + 1) + px + 1] = sq[py * (pw + 1) + px + 1] + b;
                    }
                }
                let mut w = [-1f32; 37];
                let mut bester = (-1f32, 0f32, 0f32);
                let lo = SUCHE - suche;
                for oy in lo..=SUCHE + suche {
                    for ox in lo..=SUCHE + suche {
                        let r = |a: &[f32]| a[(oy + th) * (pw + 1) + ox + tw] + a[oy * (pw + 1) + ox] - a[oy * (pw + 1) + ox + tw] - a[(oy + th) * (pw + 1) + ox];
                        let (s1, s2) = (r(&si), r(&sq));
                        let var = s2 - s1 * s1 / nn;
                        if var < 1.0 { continue; }
                        let inv = 1.0 / var.sqrt();
                        for (vi, (k, v)) in m.vorlagen.iter().enumerate() {
                            if !alle && vi % VARIANTEN.len() != 0 { continue; }
                            // feste Breite 16: in Spuren summieren, damit der Übersetzer vektorisiert
                            let mut acc = [0f32; TW];
                            for ty in 0..th {
                                let b = (oy + ty) * pw + ox;
                                let pz: &[f32; TW] = patch[b..b + TW].try_into().unwrap();
                                let vz: &[f32; TW] = v[ty * TW..(ty + 1) * TW].try_into().unwrap();
                                for i in 0..TW { acc[i] += pz[i] * vz[i]; }
                            }
                            let dot = acc.iter().sum::<f32>();
                            let ncc = dot * inv;
                            if ncc > w[*k] { w[*k] = ncc; }
                            if ncc > bester.0 { bester = (ncc, ox as f32 - SUCHE as f32, oy as f32 - SUCHE as f32); }
                        }
                    }
                }
                werte.push(w);
                versatz.push((bester.1, bester.2, bester.0));
            }
        }
        Lesung { zeilen, n, werte, versatz, h: *h, ls }
    }
}

/// Homographie aus Punktpaaren mit einmaligem Entfernen von Ausreißern (Grenze in Bildpixeln: 0,4 Teilungen).
fn ausgleich(paare: &[((f32, f32), (f32, f32))], teilung: f32) -> Option<Homographie> {
    let h1 = Homographie::aus_punkten(paare)?;
    let gut: Vec<_> = paare.iter().copied().filter(|&(u, x)| {
        let y = h1.abbilden(u.0, u.1);
        ((y.0 - x.0).powi(2) + (y.1 - x.1).powi(2)).sqrt() < 0.4 * teilung
    }).collect();
    if gut.len() < paare.len() / 2 || gut.len() < 8 { return Some(h1); }
    Homographie::aus_punkten(&gut).or(Some(h1))
}

/// Homographie aus gemessenen Zellversätzen nachführen.
fn nachfuehren(l: &Lesung, tw: usize) -> Option<Homographie> {
    let mut paare = Vec::new();
    for zi in 0..l.zeilen {
        for ci in 0..l.n {
            let (dx, dy, g) = l.versatz[zi * l.n + ci];
            if g < 0.6 { continue; }
            let (cx, cy) = ((ci as f32 + 0.5) * tw as f32, zi as f32 * l.ls);
            paare.push(((cx, cy), l.h.abbilden(cx + dx, cy + dy)));
        }
    }
    if paare.len() < l.n { return None; }
    let h1 = Homographie::aus_punkten(&paare)?;
    // Ausreißer (falsche Verschiebung) entfernen und neu anpassen
    let skala = {
        let (a, b) = (l.h.abbilden(0.0, 0.0), l.h.abbilden(tw as f32, 0.0));
        ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt() / tw as f32
    };
    let gut: Vec<_> = paare.iter().copied().filter(|&(u, x)| {
        let y = h1.abbilden(u.0, u.1);
        ((y.0 - x.0).powi(2) + (y.1 - x.1).powi(2)).sqrt() < 1.5 * skala
    }).collect();
    if gut.len() < l.n { return Some(h1); }
    Homographie::aus_punkten(&gut).or(Some(h1))
}

struct Dekodiert { zeilen: Vec<String>, sicher: f32, abstand: f32 }

const ZIFFERNVORRANG: f32 = 0.08;

/// Buchstaben, die einer Ziffer zum Verwechseln ähneln.
fn ziffer_zu(c: u8) -> Option<u8> {
    Some(match c { b'O' | b'Q' | b'D' => b'0', b'I' => b'1', b'Z' => b'2', b'S' => b'5', b'G' => b'6', b'B' => b'8', _ => return None })
}

/// Beste erlaubte Zeichen je Zelle; bei falscher Prüfziffer werden knappe Verwechslungen einzeln probiert.
fn dekodiere(format: MrzFormat, werte: &[[f32; 37]]) -> Option<Dekodiert> {
    let n = format.laenge();
    let mk = maske(format);
    if werte.len() != n * format.zeilen() { return None; }
    let mut zeilen: Vec<Vec<u8>> = Vec::new();
    let mut zweite: Vec<(usize, usize, u8, f32)> = Vec::new(); // (Zeile, Spalte, Zeichen, Abstand)
    let mut sicher = f32::MAX;
    let mut abstand = f32::MAX;
    for (zi, m) in mk.iter().enumerate() {
        let mut z = Vec::with_capacity(n);
        for ci in 0..n {
            let w = &werte[zi * n + ci];
            let mut best = (f32::MIN, 0usize);
            let mut zw = (f32::MIN, 0usize);
            for k in 0..37 {
                if !erlaubt(m[ci], k) { continue; }
                if w[k] > best.0 { zw = best; best = (w[k], k); } else if w[k] > zw.0 { zw = (w[k], k); }
            }
            // Ziffernvorrang in gemischten Feldern: Vertauschungen wie 0/O heben sich in der 7-3-1-Summe paarweise auf.
            let mut regel = false;
            if m[ci] == b'X' && best.1 >= 10 {
                if let Some(d) = ziffer_zu(ZEICHEN[best.1]) {
                    let kd = (d - b'0') as usize;
                    if w[kd] >= best.0 - ZIFFERNVORRANG { zw = best; best = (w[kd], kd); regel = true; }
                }
            }
            // Reine Ziffernfelder schützt die Prüfziffer gegen jede einzelne Verwechslung, die übrigen nicht.
            if !regel && !matches!(m[ci], b'Z' | b'D' | b'C') && zw.0 > f32::MIN { abstand = abstand.min(best.0 - zw.0); }
            sicher = sicher.min(best.0);
            z.push(ZEICHEN[best.1]);
            if zw.0 > f32::MIN && best.0 - zw.0 < 0.12 { zweite.push((zi, ci, ZEICHEN[zw.1], best.0 - zw.0)); }
        }
        zeilen.push(z);
    }
    let als_text = |z: &[Vec<u8>]| z.iter().map(|l| String::from_utf8_lossy(l).to_string()).collect::<Vec<_>>();
    let t = als_text(&zeilen);
    let r: Vec<&str> = t.iter().map(|s| s.as_str()).collect();
    if pruefe(format, &r) { return Some(Dekodiert { zeilen: t, sicher, abstand }); }
    // Eine knappe Alternative probieren (nur wenn genau eine die Prüfung besteht)
    zweite.sort_by(|a, b| a.3.total_cmp(&b.3));
    let mut gefunden: Option<Vec<String>> = None;
    for &(zi, ci, c, _) in zweite.iter().take(8) {
        let alt = zeilen[zi][ci];
        zeilen[zi][ci] = c;
        let t = als_text(&zeilen);
        let r: Vec<&str> = t.iter().map(|s| s.as_str()).collect();
        if pruefe(format, &r) {
            if gefunden.is_some() { return None; }
            gefunden = Some(t);
        }
        zeilen[zi][ci] = alt;
    }
    gefunden.map(|t| Dekodiert { zeilen: t, sicher, abstand })
}

fn formate(n: usize, zeilen: usize) -> &'static [MrzFormat] {
    match (zeilen, n) {
        (3, 30) => &[MrzFormat::Td1],
        (2, 44) => &[MrzFormat::Td3, MrzFormat::MrvA],
        (2, 36) => &[MrzFormat::Td2, MrzFormat::MrvB],
        _ => &[],
    }
}

/// Visa erkennt man am Dokumenttyp „V“.
fn format_passt(f: MrzFormat, erste: &str) -> bool {
    let visum = erste.starts_with('V');
    matches!(f, MrzFormat::MrvA | MrzFormat::MrvB) == visum || f == MrzFormat::Td1
}

const MIN_SICHERHEIT: f32 = 0.45;
const MIN_ABSTAND: f32 = 0.015;

// ---- Ablauf ----------------------------------------------------------------------------------

struct Kandidat { lesung: Lesung, ecken: [(f32, f32); 4] }

/// Findet Zonen im Bild und liest sie; liefert Kandidaten in absteigender Güte.
fn lies_kandidaten(b: Bild, max_versuche: usize) -> Vec<Kandidat> {
    let m = muster();
    let lang = b.w.max(b.h);
    let mut faktoren = vec![lang.div_ceil(1400).max(1)];
    if faktoren[0] > 1 { faktoren.push((faktoren[0] / 2).max(1)); }
    let mut pyr = Pyramide { stufen: vec![b] };
    let mut aus = Vec::new();
    for f in faktoren {
        let arbeit = pyr.stufen[0].verkleinert(f);
        let bin = binarisiere(&arbeit);
        let k = komponenten(&bin, arbeit.w, arbeit.h);
        // vier Lagen: 0°, 180°, 90°, 270° – Koordinaten drehen, Zeilen suchen, Ecken zurückdrehen
        let mut lesbar = false;
        for lage in 0..4 {
            let (w, h) = (arbeit.w as i32, arbeit.h as i32);
            let dreh = |x: i32, y: i32| -> (i32, i32) {
                match lage { 0 => (x, y), 1 => (w - 1 - x, h - 1 - y), 2 => (h - 1 - y, x), _ => (y, w - 1 - x) }
            };
            let zuruck = |x: f32, y: f32| -> (f32, f32) {
                let (wf, hf) = (w as f32, h as f32);
                match lage { 0 => (x, y), 1 => (wf - 1.0 - x, hf - 1.0 - y), 2 => (y, hf - 1.0 - x), _ => (wf - 1.0 - y, x) }
            };
            let kd: Vec<Komp> = k.iter().map(|q| {
                let (a, bb) = (dreh(q.x0, q.y0), dreh(q.x1, q.y1));
                Komp { x0: a.0.min(bb.0), y0: a.1.min(bb.1), x1: a.0.max(bb.0), y1: a.1.max(bb.1), n: q.n }
            }).collect();
            let hoehe = if lage >= 2 { arbeit.w } else { arbeit.h };
            let zeilen = finde_zeilen(&kd, hoehe);
            let zonen = finde_zonen(&zeilen);
            for (_, zone) in zonen.into_iter().take(max_versuche) {
                let zn = zone.zeilen.len();
                let (erste, letzte) = (&zone.zeilen[0], &zone.zeilen[zn - 1]);
                let abstand = (letzte.c - erste.c) / (zn - 1) as f32;
                let versal = zone.zeilen.iter().map(|z| z.versal).sum::<f32>() / zn as f32;
                let ls = m.versal * abstand / versal;
                let tw = m.tw as f32;
                let (u0, u1) = (tw / 2.0, (zone.n as f32 - 0.5) * tw);
                let v1 = (zn - 1) as f32 * ls;
                let teilung = zone.zeilen.iter().map(|z| z.teilung).sum::<f32>() / zn as f32 * f as f32;
                // Zellmitten der Randzellen: gemessen, sonst links oder rechts verankert
                let spanne = |z: &Zeile| ((z.t1 - z.t0) - 2.0 * RAND * z.teilung) / (zone.n - 1) as f32 / z.teilung;
                let abweichung = zone.zeilen.iter().map(|z| (spanne(z) - 1.0).abs()).fold(0f32, f32::max);
                let varianten: &[u8] = if abweichung > 0.025 { &[0, 1, 2] } else { &[0] };
                for &var in varianten {
                    let enden = |z: &Zeile| -> (f32, f32) {
                        let (l, r) = (z.t0 + RAND * z.teilung, z.t1 - RAND * z.teilung);
                        let s = (zone.n - 1) as f32 * z.teilung;
                        match var { 0 => (l, r), 1 => (l, l + s), _ => (r - s, r) }
                    };
                    let bild_punkt = |z: &Zeile, t: f32| {
                        let p = z.punkt(t);
                        let q = zuruck(p.0, p.1);
                        ((q.0 + 0.5) * f as f32 - 0.5, (q.1 + 0.5) * f as f32 - 0.5)
                    };
                    let (e0, e1) = (enden(erste), enden(letzte));
                    let ecken = [bild_punkt(erste, e0.0), bild_punkt(erste, e0.1), bild_punkt(letzte, e1.1), bild_punkt(letzte, e1.0)];
                    let Some(hg) = Homographie::aus_punkten(&[((u0, 0.0), ecken[0]), ((u1, 0.0), ecken[1]), ((u1, v1), ecken[2]), ((u0, v1), ecken[3])]) else { continue };
                    // Startgeometrie aus allen Zeichen: Zellindex fortlaufend mit örtlicher Teilung vergeben (Perspektive
                    // ändert die Teilung entlang der Zeile), dann Ausgleich über alle Punkte. Vier Ecken auf zwei eng
                    // benachbarten Zeilen bestimmen die Perspektive längs der Zeile nur ungenau.
                    let mut paare = Vec::new();
                    for (zi, z) in zone.zeilen.iter().enumerate() {
                        let (l, r) = enden(z);
                        let mut pkt: Vec<(f32, (f32, f32))> = z.glieder.iter().filter(|&&g| kd[g].w() <= 1.3 * z.teilung)
                            .map(|&g| (kd[g].cx() * z.d.0 + kd[g].cy() * z.d.1, (kd[g].cx(), kd[g].cy()))).collect();
                        pkt.sort_by(|a, b| a.0.total_cmp(&b.0));
                        let von_rechts = var == 2;
                        if von_rechts { pkt.reverse(); }
                        let mut p = z.teilung;
                        let mut letzter: Option<(f32, i32)> = None;
                        for &(t, c) in &pkt {
                            let i = match letzter {
                                None => if von_rechts { zone.n as i32 - 1 - ((r - t) / p).round() as i32 } else { ((t - l) / p).round() as i32 },
                                Some((t0, i0)) => {
                                    let d = (t - t0).abs();
                                    let schritt = ((d / p).round() as i32).max(1);
                                    if schritt == 1 { p = 0.8 * p + 0.2 * d; }
                                    if von_rechts { i0 - schritt } else { i0 + schritt }
                                }
                            };
                            letzter = Some((t, i));
                            if i >= 0 && (i as usize) < zone.n {
                                let q = zuruck(c.0, c.1);
                                paare.push((((i as f32 + 0.5) * tw, zi as f32 * ls), ((q.0 + 0.5) * f as f32 - 0.5, (q.1 + 0.5) * f as f32 - 0.5)));
                            }
                        }
                    }
                    let hg = if paare.len() >= zone.n { ausgleich(&paare, teilung).unwrap_or(hg) } else { hg };
                    let mut leser = Leser { pyr: &mut pyr, skala: teilung / tw };
                    let mut l = leser.lies(&hg, zn, zone.n, ls, 2, false);
                    if mittelwert(&l) < 0.5 { diag!("verworfen: Mittel {:.3}", mittelwert(&l)); continue; }
                    let mut ls = ls;
                    for runde in 0..2 {
                        let Some(h2) = nachfuehren(&l, m.tw) else { break };
                        if runde == 0 {
                            // Zeilenabstand in Normpixeln (= Glyphenhöhe im Bild) nachmessen: Umrisshöhen wachsen mit der Unschärfe
                            let mut beste = (f32::MIN, ls);
                            for fak in [0.88f32, 0.94, 1.0, 1.06, 1.12] {
                                let ls2 = ls * fak;
                                // Homographie so umrechnen, dass die Zeilen im Bild bleiben, die Normhöhe aber wechselt
                                let hs = Homographie(mul(&h2.0, &[1.0, 0.0, 0.0, 0.0, 1.0 / fak as f64, 0.0, 0.0, 0.0, 1.0]));
                                let t = leser.lies_teil(&hs, zn, zone.n, ls2, 1, false, 3);
                                let g = mittelwert_gueltig(&t);
                                if g > beste.0 { beste = (g, fak); }
                            }
                            let fak = beste.1;
                            ls *= fak;
                            let hs = Homographie(mul(&h2.0, &[1.0, 0.0, 0.0, 0.0, 1.0 / fak as f64, 0.0, 0.0, 0.0, 1.0]));
                            l = leser.lies(&hs, zn, zone.n, ls, 2, false);
                        } else {
                            l = leser.lies(&h2, zn, zone.n, ls, 1, true);
                        }
                    }
                    let v1 = (zn - 1) as f32 * l.ls;
                    let ecken = [l.h.abbilden(u0, 0.0), l.h.abbilden(u1, 0.0), l.h.abbilden(u1, v1), l.h.abbilden(u0, v1)];
                    let gut = gueltig(&l).is_some();
                    if diagnose() {
                        let mittel = l.werte.iter().map(|w| w.iter().fold(f32::MIN, |a, &b| a.max(b))).sum::<f32>() / l.werte.len() as f32;
                        let f0 = formate(l.n, l.zeilen)[0];
                        let roh: Vec<String> = (0..l.zeilen).map(|zi| (0..l.n).map(|ci| { let w = &l.werte[zi * l.n + ci]; let k = (0..37).max_by(|&a, &b| w[a].total_cmp(&w[b])).unwrap(); ZEICHEN[k] as char }).collect()).collect();
                        let min: Vec<String> = (0..l.zeilen).map(|zi| (0..l.n).map(|ci| { let w = &l.werte[zi * l.n + ci]; let b = w.iter().fold(f32::MIN, |a, &b| a.max(b)); char::from(b'0' + ((b * 10.0).clamp(0.0, 9.0)) as u8) }).collect()).collect();
                        diag!("lage {lage} f {f} n {} zeilen {zn} var {var} abw {abweichung:.3} versal {versal:.1} teilung {teilung:.1} ls {ls:.1} mittel {mittel:.3} gültig {gut} ({})", zone.n, f0.name());
                        for (r, m) in roh.iter().zip(&min) { diag!("   {r}\n   {m}"); }
                    }
                    aus.push(Kandidat { lesung: l, ecken });
                    if gut { return aus; }
                    if mittelwert(&aus.last().unwrap().lesung) >= 0.8 { lesbar = true; }
                }
            }
            // Zone gut lesbar, aber ungültig: nach der Gegenlage (Kopfstand) ergeben weitere Lagen nichts Besseres, wohl
            // aber eine feinere Auflösung (kleine Schrift in großen Bildern). Auf dem Kopf stehende OCR-B-Zeichen ähneln
            // den aufrechten zu sehr, um schon vorher abzubrechen.
            if lesbar && lage % 2 == 1 { break; }
        }
    }
    aus
}

fn mittelwert(l: &Lesung) -> f32 {
    l.werte.iter().map(|w| w.iter().fold(f32::MIN, |a, &b| a.max(b))).sum::<f32>() / l.werte.len().max(1) as f32
}

fn mittelwert_gueltig(l: &Lesung) -> f32 {
    let v: Vec<f32> = l.werte.iter().map(|w| w.iter().fold(f32::MIN, |a, &b| a.max(b))).filter(|&x| x > -1.0).collect();
    v.iter().sum::<f32>() / v.len().max(1) as f32
}

fn gueltig(l: &Lesung) -> Option<(MrzFormat, Dekodiert)> {
    for &f in formate(l.n, l.zeilen) {
        if let Some(d) = dekodiere(f, &l.werte) {
            if format_passt(f, &d.zeilen[0]) && d.sicher >= MIN_SICHERHEIT && d.abstand >= MIN_ABSTAND { return Some((f, d)); }
        }
    }
    None
}

fn treffer(f: MrzFormat, d: Dekodiert, ecken: [(f32, f32); 4]) -> MrzTreffer {
    let r: Vec<&str> = d.zeilen.iter().map(|s| s.as_str()).collect();
    MrzTreffer { felder: felder(f, &r), format: f, sicherheit: d.sicher, abstand: d.abstand, ecken, zeilen: d.zeilen }
}

/// Liest die MRZ aus einem Graustufenbild (1 Byte je Pixel, `zeilenabstand` Bytes je Bildzeile).
/// Liefert nur dann etwas, wenn alle Prüfziffern stimmen.
pub fn lies_bild(grau: &[u8], breite: u32, hoehe: u32, zeilenabstand: u32) -> Option<MrzTreffer> {
    let b = Bild::aus(grau, breite as usize, hoehe as usize, zeilenabstand as usize)?;
    let k = lies_kandidaten(b, 4);
    let l = k.last()?;
    let (f, d) = gueltig(&l.lesung)?;
    Some(treffer(f, d, l.ecken))
}

/// Kamerafolge: sammelt die Zellwerte mehrerer Bilder, stimmt zeichenweise ab und meldet erst,
/// wenn die abgestimmten Zeilen alle Prüfziffern bestehen und mindestens `min_bilder` Bilder beitrugen.
pub struct MrzLeser {
    pub min_bilder: usize,
    stimmen: Vec<(usize, usize, std::collections::VecDeque<Vec<[f32; 37]>>)>,
}

impl Default for MrzLeser { fn default() -> Self { Self::new() } }

impl MrzLeser {
    pub fn new() -> Self { MrzLeser { min_bilder: 2, stimmen: Vec::new() } }

    pub fn zuruecksetzen(&mut self) { self.stimmen.clear(); }

    pub fn bild(&mut self, grau: &[u8], breite: u32, hoehe: u32, zeilenabstand: u32) -> Option<MrzTreffer> {
        let b = Bild::aus(grau, breite as usize, hoehe as usize, zeilenabstand as usize)?;
        let k = lies_kandidaten(b, 2);
        // bester Kandidat: gültig, sonst höchste mittlere Übereinstimmung
        let mittel = |l: &Lesung| l.werte.iter().map(|w| w.iter().fold(f32::MIN, |a, &b| a.max(b))).sum::<f32>() / l.werte.len() as f32;
        let kand = k.into_iter().max_by(|a, b| {
            let (ga, gb) = (gueltig(&a.lesung).is_some(), gueltig(&b.lesung).is_some());
            ga.cmp(&gb).then(mittel(&a.lesung).total_cmp(&mittel(&b.lesung)))
        })?;
        let l = &kand.lesung;
        if mittel(l) < 0.55 { return None; }
        let i = match self.stimmen.iter().position(|s| s.0 == l.zeilen && s.1 == l.n) {
            Some(i) => i,
            None => { self.stimmen.push((l.zeilen, l.n, Default::default())); self.stimmen.len() - 1 }
        };
        let s = &mut self.stimmen[i].2;
        s.push_back(l.werte.clone());
        while s.len() > 12 { s.pop_front(); }
        if s.len() < self.min_bilder { return None; }
        let mut summe = vec![[0f32; 37]; l.werte.len()];
        for b in s.iter() { for (a, w) in summe.iter_mut().zip(b) { for k in 0..37 { a[k] += w[k]; } } }
        let anz = s.len() as f32;
        summe.iter_mut().for_each(|a| a.iter_mut().for_each(|x| *x /= anz));
        let lz = Lesung { werte: summe, ..l.clone() };
        let (f, d) = gueltig(&lz)?;
        Some(treffer(f, d, kand.ecken))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pruefziffern_und_felder() {
        let td3 = ["P<UTOERIKSSON<<ANNA<MARIA<<<<<<<<<<<<<<<<<<<", "L898902C36UTO7408122F1204159ZE184226B<<<<<10"];
        assert!(pruefe(MrzFormat::Td3, &td3));
        let f = felder(MrzFormat::Td3, &td3);
        assert_eq!((f.name.as_str(), f.vornamen.as_str(), f.nummer.as_str()), ("ERIKSSON", "ANNA MARIA", "L898902C3"));
        assert_eq!((f.geburtsdatum.as_str(), f.ablaufdatum.as_str(), f.geschlecht.as_str()), ("740812", "120415", "F"));
        assert_eq!(f.optionale_daten, "ZE184226B");
        let td1 = ["I<UTOD231458907<<<<<<<<<<<<<<<", "7408122F1204159UTO<<<<<<<<<<<6", "ERIKSSON<<ANNA<MARIA<<<<<<<<<<"];
        assert!(pruefe(MrzFormat::Td1, &td1));
        let de = ["IDD<<T220001293<<<<<<<<<<<<<<<", "6408125<2010315D<<<<<<<<<<<<<4", "MUSTERMANN<<ERIKA<<<<<<<<<<<<<"];
        assert!(pruefe(MrzFormat::Td1, &de));
        let f = felder(MrzFormat::Td1, &de);
        assert_eq!((f.ausstellerstaat.as_str(), f.nummer.as_str(), f.geschlecht.as_str()), ("D", "T22000129", ""));
        let mut falsch = td3;
        falsch[1] = "L898902C36UTO7408122F1204159ZE184226B<<<<<11";
        assert!(!pruefe(MrzFormat::Td3, &falsch));
        assert_eq!(datum_lesbar("640812", false, 2026).as_deref(), Some("12.08.1964"));
        assert_eq!(datum_lesbar("270228", true, 2026).as_deref(), Some("28.02.2027"));
    }

    #[test]
    fn muster_geladen() {
        let m = muster();
        assert_eq!(m.vorlagen.len(), 37 * VARIANTEN.len());
        assert!(m.versal > 10.0);
    }
}
