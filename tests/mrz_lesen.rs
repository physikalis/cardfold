//! Tests der MRZ-Erkennung: Glyphendaten, synthetische Ausweise und Pässe mit Störungen,
//! amtliche Musterfälle, echte Musterbilder (testdata/mrz) und Laufzeit.
//!
//! Volle Zahl der Zufallsfälle (je 250 für TD1 und TD3) im Release-Build:
//!     cargo test --release -j 2 --test mrz_lesen -- --nocapture
//! Glyphendaten neu erzeugen:
//!     cargo test --release -j 2 --test mrz_lesen glyphen_erzeugen -- --ignored

#[path = "../src/mrz_lesen.rs"]
#[allow(dead_code)]
mod mrz_lesen;

use mrz_lesen::*;
use resvg::{tiny_skia, usvg};
use std::sync::OnceLock;

const SCHRIFT: &str = "data/mrz/OCRB.otf";
const GLYPHEN: &str = "data/mrz/OCR-B Glyphen.bin";

fn optionen() -> &'static usvg::Options<'static> {
    static O: OnceLock<usvg::Options<'static>> = OnceLock::new();
    O.get_or_init(|| {
        let mut o = usvg::Options::default();
        let db = o.fontdb_mut();
        db.load_font_data(std::fs::read(SCHRIFT).expect("OCR-B"));
        db.load_font_data(std::fs::read("ui/fonts/Manrope-Variable.ttf").expect("Manrope"));
        o
    })
}

/// SVG → Graustufen (weißer Grund).
fn zeichne(svg: &str, w: u32, h: u32) -> Vec<u8> {
    let t = usvg::Tree::from_str(svg, optionen()).expect("SVG");
    let mut p = tiny_skia::Pixmap::new(w, h).unwrap();
    p.fill(tiny_skia::Color::WHITE);
    let s = w as f32 / t.size().width();
    resvg::render(&t, tiny_skia::Transform::from_scale(s, s), &mut p.as_mut());
    p.data().chunks(4).map(|c| ((c[0] as u32 * 3 + c[1] as u32 * 6 + c[2] as u32) / 10) as u8).collect()
}

fn esc(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;") }

fn umriss(g: &[u8], w: usize) -> Option<(usize, usize, usize, usize)> {
    let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
    for (i, &v) in g.iter().enumerate() {
        if v < 128 { let (x, y) = (i % w, i / w); x0 = x0.min(x); y0 = y0.min(y); x1 = x1.max(x); y1 = y1.max(y); }
    }
    (x0 != usize::MAX).then_some((x0, y0, x1, y1))
}

/// Vorschub der OCR-B in Einheiten der Schriftgröße (gemessen).
fn vorschub() -> f32 {
    static V: OnceLock<f32> = OnceLock::new();
    *V.get_or_init(|| {
        let m = |s: &str| {
            let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="3000" height="300"><text x="10" y="200" font-family="OCR B" font-size="100">{s}</text></svg>"#);
            umriss(&zeichne(&svg, 3000, 300), 3000).unwrap().2 as f32
        };
        (m("HHHHHHHHHHH") - m("H")) / 10.0 / 100.0
    })
}

// ---- Glyphendaten ----------------------------------------------------------------------------

const ZEICHENSATZ: &str = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ<";

fn glyphen_bauen() -> Vec<u8> {
    let (hw, f) = (48usize, 3usize);
    let fs = hw as f32 / vorschub();
    // Versalhöhe aus „H“
    let probe = |c: char, hh: usize, grund: f32| {
        let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{hw}" height="{hh}"><text x="0" y="{grund}" font-family="OCR B" font-size="{fs}">{}</text></svg>"#, esc(&c.to_string()));
        zeichne(&svg, hw as u32, hh as u32)
    };
    let (_, o, _, u) = umriss(&probe('H', 200, 150.0), hw).unwrap();
    let versal = (u + 1 - o) as f32;
    let th = ((versal * 1.42) / f as f32).round() as usize;
    let hh = th * f;
    let grund = hh as f32 / 2.0 + versal / 2.0;
    let mut aus = b"MRZG".to_vec();
    aus.extend_from_slice(&[1, hw as u8, hh as u8, f as u8, (hh as f32 / 2.0 - versal / 2.0).round() as u8, (hh as f32 / 2.0 + versal / 2.0).round() as u8]);
    for c in ZEICHENSATZ.chars() {
        let g = probe(c, hh, grund);
        let (x0, y0, x1, y1) = umriss(&g, hw).unwrap();
        assert!(x0 > 0 && x1 < hw - 1 && y0 > 0 && y1 < hh - 1, "Glyphe {c} ragt aus der Zelle: {:?}", (x0, y0, x1, y1));
        let mut bits = vec![0u8; (hw * hh).div_ceil(8)];
        for (i, &v) in g.iter().enumerate() { if v < 128 { bits[i / 8] |= 0x80 >> (i % 8); } }
        aus.extend_from_slice(&bits);
    }
    aus
}

#[test]
#[ignore]
fn glyphen_erzeugen() {
    let g = glyphen_bauen();
    std::fs::write(GLYPHEN, &g).unwrap();
    // Vorschau als PGM
    let (hw, hh) = (g[5] as usize, g[6] as usize);
    let b = (hw * hh).div_ceil(8);
    let mut pgm = format!("P5 {} {} 255\n", hw * 37, hh).into_bytes();
    for y in 0..hh { for k in 0..37 { for x in 0..hw { let i = y * hw + x; pgm.push(if g[10 + k * b + i / 8] >> (7 - i % 8) & 1 == 1 { 0 } else { 255 }); } } }
    std::fs::write(std::env::temp_dir().join("mrz-glyphen.pgm"), pgm).unwrap();
    println!("{} Bytes, Zelle {}×{}, Versal {}–{}", g.len(), hw, hh, g[8], g[9]);
}

#[test]
fn glyphen_aktuell() {
    assert_eq!(std::fs::read(GLYPHEN).unwrap(), glyphen_bauen(), "data/mrz/OCR-B Glyphen.bin neu erzeugen (glyphen_erzeugen)");
}

// ---- Zufall und MRZ-Erzeugung ----------------------------------------------------------------

struct Zufall(u64);
impl Zufall {
    fn n(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
    fn f(&mut self) -> f32 { (self.n() >> 40) as f32 / (1u64 << 24) as f32 }
    fn bereich(&mut self, a: f32, b: f32) -> f32 { a + (b - a) * self.f() }
    fn int(&mut self, a: usize, b: usize) -> usize { a + (self.n() % (b - a + 1) as u64) as usize }
    fn wahl<'a, T>(&mut self, v: &'a [T]) -> &'a T { &v[self.int(0, v.len() - 1)] }
    fn gauss(&mut self) -> f32 { let (a, b) = (self.f().max(1e-7), self.f()); (-2.0 * a.ln()).sqrt() * (std::f32::consts::TAU * b).cos() }
    fn text(&mut self, n: usize, zeichen: &[u8]) -> String { (0..n).map(|_| *self.wahl(zeichen) as char).collect() }
    fn wort(&mut self, a: usize, b: usize, zeichen: &[u8]) -> String { let n = self.int(a, b); self.text(n, zeichen) }
}

const BUCHST: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const ALNUM: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const STAATEN: &[&str] = &["D<<", "UTO", "FRA", "NLD", "AUT", "PER", "CHE", "ITA", "ESP", "GBR", "POL", "BEL", "SWE", "USA"];

fn pz(s: &str) -> char { pruefziffer(s.as_bytes()) as char }
fn fuell(s: &str, n: usize) -> String { let mut t: String = s.chars().take(n).collect(); while t.len() < n { t.push('<'); } t }

fn datum(z: &mut Zufall) -> String { format!("{:02}{:02}{:02}", z.int(0, 99), z.int(1, 12), z.int(1, 28)) }

fn name(z: &mut Zufall, n: usize) -> String {
    let mut s = z.wort(3, 12, BUCHST);
    if z.f() < 0.2 { s += "<"; s += &z.wort(3, 8, BUCHST); }
    s += "<<";
    for i in 0..z.int(1, 3) { if i > 0 { s += "<"; } s += &z.wort(2, 9, BUCHST); }
    fuell(&s, n)
}

fn td3_zufall(z: &mut Zufall) -> Vec<String> {
    let typ = *z.wahl(&["P<", "PP", "PO", "PD"]);
    let staat = *z.wahl(STAATEN);
    let l1 = format!("{typ}{staat}{}", name(z, 39));
    let nr = z.text(9, ALNUM);
    let (geb, ab) = (datum(z), datum(z));
    let pn = if z.f() < 0.5 { "<".repeat(14) } else { fuell(&z.wort(5, 14, ALNUM), 14) };
    let pnpz = if pn.chars().all(|c| c == '<') { '<' } else { pz(&pn) };
    let sex = *z.wahl(&['M', 'F', '<']);
    let nat = *z.wahl(STAATEN);
    let g = format!("{nr}{}{geb}{}{ab}{}{pn}{pnpz}", pz(&nr), pz(&geb), pz(&ab));
    let l2 = format!("{nr}{}{nat}{geb}{}{sex}{ab}{}{pn}{pnpz}{}", pz(&nr), pz(&geb), pz(&ab), pz(&g));
    vec![l1, l2]
}

fn td1_zufall(z: &mut Zufall) -> Vec<String> {
    let typ = *z.wahl(&["ID", "I<", "IR", "AC", "IP"]);
    let staat = *z.wahl(STAATEN);
    let nr = z.text(9, ALNUM);
    let o1 = if z.f() < 0.6 { "<".repeat(15) } else { fuell(&z.wort(3, 15, ALNUM), 15) };
    let l1 = format!("{typ}{staat}{nr}{}{o1}", pz(&nr));
    let (geb, ab) = (datum(z), datum(z));
    let o2 = if z.f() < 0.6 { "<".repeat(11) } else { fuell(&z.wort(3, 11, ALNUM), 11) };
    let sex = *z.wahl(&['M', 'F', '<']);
    let nat = *z.wahl(STAATEN);
    let g = format!("{}{geb}{}{ab}{}{o2}", &l1[5..30], pz(&geb), pz(&ab));
    let l2 = format!("{geb}{}{sex}{ab}{}{nat}{o2}{}", pz(&geb), pz(&ab), pz(&g));
    vec![l1, l2, name(z, 30)]
}

// ---- Synthetische Dokumente ------------------------------------------------------------------

struct Grau { w: usize, h: usize, px: Vec<u8> }

/// Ausweiskarte oder Passdatenseite (Pixel je mm `s`) mit Hintergrund, Text, Bild und MRZ unten.
fn dokument(zeilen: &[String], s: f32, z: &mut Zufall) -> Grau {
    let (bw, bh) = if zeilen.len() == 3 { (85.6, 53.98) } else { (125.0, 88.0) };
    let (w, h) = ((bw * s) as u32, (bh * s) as u32);
    let papier = z.int(205, 250);
    let tinte = z.int(0, 70);
    let mut svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {bw} {bh}"><rect width="{bw}" height="{bh}" fill="rgb({papier},{papier},{})"/>"#, papier - 10);
    // Guillochen
    for i in 0..z.int(4, 14) {
        let (a, f, y0) = (z.bereich(1.0, 6.0), z.bereich(0.05, 0.4), z.bereich(0.0, bh));
        let g = papier - z.int(15, 45);
        let mut d = format!("M0 {y0}");
        for x in 1..=(bw as i32) { d += &format!(" L{x} {}", y0 + a * (x as f32 * f + i as f32).sin()); }
        svg += &format!(r#"<path d="{d}" fill="none" stroke="rgb({g},{g},{g})" stroke-width="{}"/>"#, z.bereich(0.05, 0.25));
    }
    // Lichtbild und Beschriftung
    svg += &format!(r#"<rect x="4" y="9" width="{}" height="{}" rx="1" fill="rgb(120,110,100)"/>"#, bw * 0.27, bh * 0.5);
    let sans = |svg: &mut String, x: f32, y: f32, g: f32, t: &str| *svg += &format!(r#"<text x="{x}" y="{y}" font-family="Manrope" font-weight="700" font-size="{g}" fill="rgb(40,40,60)">{}</text>"#, esc(t));
    sans(&mut svg, 4.0, 6.0, 3.2, if zeilen.len() == 3 { "PERSONALAUSWEIS · IDENTITY CARD" } else { "REISEPASS · PASSPORT · PASSEPORT" });
    for (i, t) in ["Name/Surname", "MUSTERMANN", "Vornamen/Given names", "ERIKA", "Geburtstag", "12.08.1964", "Gültig bis", "31.10.2030"].iter().enumerate() {
        sans(&mut svg, bw * 0.36, 11.0 + i as f32 * 3.6, if i % 2 == 0 { 1.6 } else { 2.6 }, t);
    }
    // MRZ: Teilung 2,54 mm, Zeilenabstand etwa 4,2 mm, unterste Grundlinie etwa 3,5 mm über dem Rand
    let teilung = 2.54 * z.bereich(0.97, 1.03);
    let gr = teilung / vorschub();
    let abstand = z.bereich(3.9, 4.6);
    let fett = z.bereich(-0.02, 0.06);
    let links = (bw - teilung * zeilen[0].len() as f32) / 2.0 + z.bereich(-0.8, 0.8);
    let unten = bh - z.bereich(3.0, 4.5);
    for (i, l) in zeilen.iter().enumerate() {
        let y = unten - (zeilen.len() - 1 - i) as f32 * abstand;
        let xs: Vec<String> = (0..l.len()).map(|k| format!("{:.3}", links + k as f32 * teilung + z.gauss() * 0.02)).collect();
        let strich = if fett > 0.0 { format!(r#" stroke="rgb({tinte},{tinte},{tinte})" stroke-width="{fett}""#) } else { String::new() };
        svg += &format!(r#"<text x="{}" y="{y}" font-family="OCR B" font-size="{gr}" fill="rgb({tinte},{tinte},{tinte})"{strich}>{}</text>"#, xs.join(" "), esc(l));
    }
    svg += "</svg>";
    Grau { w: w as usize, h: h as usize, px: zeichne(&svg, w, h) }
}

/// 8 × 8-Gleichungssystem für vier Punktpaare (h33 = 1).
fn homographie(von: &[(f32, f32); 4], nach: &[(f32, f32); 4]) -> [f64; 9] {
    let mut a = [[0f64; 9]; 8];
    for i in 0..4 {
        let ((u, v), (x, y)) = ((von[i].0 as f64, von[i].1 as f64), (nach[i].0 as f64, nach[i].1 as f64));
        a[2 * i] = [u, v, 1.0, 0.0, 0.0, 0.0, -u * x, -v * x, x];
        a[2 * i + 1] = [0.0, 0.0, 0.0, u, v, 1.0, -u * y, -v * y, y];
    }
    for c in 0..8 {
        let p = (c..8).max_by(|&i, &j| a[i][c].abs().total_cmp(&a[j][c].abs())).unwrap();
        a.swap(c, p);
        for r in 0..8 { if r != c { let f = a[r][c] / a[c][c]; for k in c..9 { a[r][k] -= f * a[c][k]; } } }
    }
    let h: Vec<f64> = (0..8).map(|i| a[i][8] / a[i][i]).collect();
    [h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7], 1.0]
}

struct Stoerung { drehung: f32, perspektive: f32, unschaerfe: f32, rauschen: f32, licht: f32, jpeg: u8, breite_anteil: f32 }

impl Stoerung {
    fn zufall(z: &mut Zufall) -> Self {
        Stoerung {
            drehung: z.bereich(-10.0, 10.0),
            perspektive: z.bereich(0.0, 0.06),
            unschaerfe: z.bereich(0.0, 1.5),
            rauschen: z.bereich(0.0, 9.0),
            licht: z.bereich(0.0, 0.5),
            jpeg: z.int(35, 90) as u8,
            breite_anteil: z.bereich(0.45, 0.9),
        }
    }
}

/// Setzt das Dokument gedreht und perspektivisch verzerrt in ein Kamerabild 1280 × 720.
fn kamerabild(d: &Grau, st: &Stoerung, z: &mut Zufall) -> Grau {
    let (w, h) = (1280usize, 720usize);
    let dok = [(0.0, 0.0), (d.w as f32, 0.0), (d.w as f32, d.h as f32), (0.0, d.h as f32)];
    // Lage zufällig wählen, bis die MRZ (untere 30 % des Dokuments) ganz im Bild liegt – so zielt man mit der Kamera
    let mut anteil = st.breite_anteil;
    let hm = loop {
        let breite = anteil * w as f32;
        let hoehe = breite * d.h as f32 / d.w as f32;
        let (cx, cy) = (w as f32 / 2.0 + z.bereich(-0.08, 0.08) * w as f32, h as f32 / 2.0 + z.bereich(-0.06, 0.06) * h as f32);
        let (s, c) = st.drehung.to_radians().sin_cos();
        let mut ecken = [(0f32, 0f32); 4];
        for (i, (ex, ey)) in [(-0.5f32, -0.5f32), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)].iter().enumerate() {
            let (px, py) = (ex * breite + z.gauss() * st.perspektive * breite, ey * hoehe + z.gauss() * st.perspektive * hoehe);
            ecken[i] = (cx + px * c - py * s, cy + px * s + py * c);
        }
        let hin = homographie(&dok, &ecken);
        let innen = [(0.0, 0.7), (1.0, 0.7), (1.0, 1.0), (0.0, 1.0)].iter().all(|&(a, b): &(f32, f32)| {
            let (u, v) = ((a * d.w as f32) as f64, (b * d.h as f32) as f64);
            let q = hin[6] * u + hin[7] * v + 1.0;
            let (x, y) = ((hin[0] * u + hin[1] * v + hin[2]) / q, (hin[3] * u + hin[4] * v + hin[5]) / q);
            x >= 4.0 && y >= 4.0 && x <= w as f64 - 4.0 && y <= h as f64 - 4.0
        });
        if innen { break homographie(&ecken, &dok); }
        anteil *= 0.97;
    };
    let grund = z.int(30, 110) as f32;
    let mut px = vec![0u8; w * h];
    let probe = |x: f32, y: f32| -> Option<f32> {
        if x < 0.0 || y < 0.0 || x >= d.w as f32 - 1.0 || y >= d.h as f32 - 1.0 { return None; }
        let (x0, y0) = (x as usize, y as usize);
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let p = |a: usize, b: usize| d.px[b * d.w + a] as f32;
        Some((p(x0, y0) * (1.0 - fx) + p(x0 + 1, y0) * fx) * (1.0 - fy) + (p(x0, y0 + 1) * (1.0 - fx) + p(x0 + 1, y0 + 1) * fx) * fy)
    };
    let (gx, gy) = (z.bereich(-1.0, 1.0), z.bereich(-1.0, 1.0));
    for y in 0..h {
        for x in 0..w {
            let mut s = 0.0;
            for (ox, oy) in [(0.25f64, 0.25f64), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                let (u, v) = (x as f64 + ox, y as f64 + oy);
                let q = hm[6] * u + hm[7] * v + 1.0;
                let (dx, dy) = ((hm[0] * u + hm[1] * v + hm[2]) / q, (hm[3] * u + hm[4] * v + hm[5]) / q);
                s += probe(dx as f32 - 0.5, dy as f32 - 0.5).unwrap_or(grund + 8.0 * (((x / 7) ^ (y / 5)) % 3) as f32);
            }
            // ungleichmäßige Helligkeit: Verlauf und Schatten
            let (nx, ny) = (x as f32 / w as f32 - 0.5, y as f32 / h as f32 - 0.5);
            let licht = 1.0 - st.licht * (0.5 + 0.5 * (gx * nx + gy * ny)).clamp(0.0, 1.0);
            px[y * w + x] = (s / 4.0 * licht).clamp(0.0, 255.0) as u8;
        }
    }
    let mut b = Grau { w, h, px };
    if st.unschaerfe > 0.3 { weichzeichnen(&mut b, st.unschaerfe); }
    for p in b.px.iter_mut() { *p = (*p as f32 + z.gauss() * st.rauschen).clamp(0.0, 255.0) as u8; }
    jpeg(&b, st.jpeg)
}

fn weichzeichnen(b: &mut Grau, sigma: f32) {
    let r = (sigma * 3.0).ceil() as i32;
    let k: Vec<f32> = (-r..=r).map(|i| (-(i * i) as f32 / (2.0 * sigma * sigma)).exp()).collect();
    let summe: f32 = k.iter().sum();
    let (w, h) = (b.w as i32, b.h as i32);
    let mut t = vec![0f32; b.px.len()];
    for y in 0..h { for x in 0..w {
        t[(y * w + x) as usize] = (-r..=r).map(|i| b.px[(y * w + (x + i).clamp(0, w - 1)) as usize] as f32 * k[(i + r) as usize]).sum::<f32>() / summe;
    } }
    for y in 0..h { for x in 0..w {
        b.px[(y * w + x) as usize] = ((-r..=r).map(|i| t[((y + i).clamp(0, h - 1) * w + x) as usize] * k[(i + r) as usize]).sum::<f32>() / summe) as u8;
    } }
}

fn jpeg(b: &Grau, q: u8) -> Grau {
    let mut buf = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, q).encode(&b.px, b.w as u32, b.h as u32, image::ExtendedColorType::L8).unwrap();
    let g = image::load_from_memory(&buf).unwrap().to_luma8();
    Grau { w: g.width() as usize, h: g.height() as usize, px: g.into_raw() }
}

fn speichern(b: &Grau, name: &str) {
    let dir = std::env::temp_dir().join("mrz-test");
    std::fs::create_dir_all(&dir).unwrap();
    image::GrayImage::from_raw(b.w as u32, b.h as u32, b.px.clone()).unwrap().save(dir.join(name)).unwrap();
}

// ---- Tests -----------------------------------------------------------------------------------

#[derive(Default)]
struct Bilanz { richtig: usize, falsch: usize, nichts: usize, abstand_richtig: Vec<f32>, sicher_richtig: Vec<f32> }

fn verteilung(v: &[f32]) -> String {
    let mut v = v.to_vec();
    v.sort_by(|a, b| a.total_cmp(b));
    if v.is_empty() { return "-".into(); }
    let q = |p: f32| v[((v.len() - 1) as f32 * p) as usize];
    format!("min {:.3}, 5 % {:.3}, Median {:.3}", q(0.0), q(0.05), q(0.5))
}

fn pruefe_fall(zeilen: &[String], bild: &Grau, b: &mut Bilanz, name: &str) {
    match lies_bild(&bild.px, bild.w as u32, bild.h as u32, bild.w as u32) {
        Some(t) if t.zeilen == zeilen => { b.richtig += 1; b.abstand_richtig.push(t.abstand); b.sicher_richtig.push(t.sicherheit); }
        Some(t) => { b.falsch += 1; println!("FALSCH {name} (Abstand {:.3}, Sicherheit {:.3}): {:?} statt {:?}", t.abstand, t.sicherheit, t.zeilen, zeilen); speichern(bild, &format!("{name}.png")); }
        None => { b.nichts += 1; if std::env::var("MRZ_SPEICHERN").is_ok() { speichern(bild, &format!("{name}.png")); } }
    }
}

fn zufallsreihe(td1: bool, anzahl: usize, saat: u64) -> Bilanz {
    let mut z = Zufall(saat);
    let mut b = Bilanz::default();
    for i in 0..anzahl {
        let zeilen = if td1 { td1_zufall(&mut z) } else { td3_zufall(&mut z) };
        let d = dokument(&zeilen, 12.0, &mut z);
        let st = Stoerung::zufall(&mut z);
        let bild = kamerabild(&d, &st, &mut z);
        pruefe_fall(&zeilen, &bild, &mut b, &format!("{}-{i:03}", if td1 { "td1" } else { "td3" }));
    }
    b
}

fn anzahl() -> usize {
    std::env::var("MRZ_FAELLE").ok().and_then(|s| s.parse().ok()).unwrap_or(if cfg!(debug_assertions) { 25 } else { 250 })
}

#[test]
fn synthetisch_td3() {
    let n = anzahl();
    let b = zufallsreihe(false, n, 0x5eed_0003);
    println!("TD3: {} von {n} erkannt ({:.1} %), {} falsch, {} ohne Treffer", b.richtig, 100.0 * b.richtig as f32 / n as f32, b.falsch, b.nichts);
    println!("TD3 Abstand richtig: {}; Sicherheit richtig: {}", verteilung(&b.abstand_richtig), verteilung(&b.sicher_richtig));
    assert_eq!(b.falsch, 0);
    assert!(b.richtig as f32 >= 0.95 * n as f32, "Quote TD3 {}/{n}", b.richtig);
}

#[test]
fn synthetisch_td1() {
    let n = anzahl();
    let b = zufallsreihe(true, n, 0x5eed_0001);
    println!("TD1: {} von {n} erkannt ({:.1} %), {} falsch, {} ohne Treffer", b.richtig, 100.0 * b.richtig as f32 / n as f32, b.falsch, b.nichts);
    println!("TD1 Abstand richtig: {}; Sicherheit richtig: {}", verteilung(&b.abstand_richtig), verteilung(&b.sicher_richtig));
    assert_eq!(b.falsch, 0);
    assert!(b.richtig as f32 >= 0.95 * n as f32, "Quote TD1 {}/{n}", b.richtig);
}

/// Die vier Musterfälle aus MRZ.js / doks.rs: ICAO-Beispiele und amtliche deutsche Muster.
const MUSTERFAELLE: &[(&str, &[&str])] = &[
    ("ICAO TD3", &["P<UTOERIKSSON<<ANNA<MARIA<<<<<<<<<<<<<<<<<<<", "L898902C36UTO7408122F1204159ZE184226B<<<<<10"]),
    ("ICAO TD1", &["I<UTOD231458907<<<<<<<<<<<<<<<", "7408122F1204159UTO<<<<<<<<<<<6", "ERIKSSON<<ANNA<MARIA<<<<<<<<<<"]),
    ("Reisepass DE", &["P<D<<MUSTERMANN<<ERIKA<<<<<<<<<<<<<<<<<<<<<<", "C01X00T478D<<6408125F2702283<<<<<<<<<<<<<<<4"]),
    ("Personalausweis DE", &["IDD<<T220001293<<<<<<<<<<<<<<<", "6408125<2010315D<<<<<<<<<<<<<4", "MUSTERMANN<<ERIKA<<<<<<<<<<<<<"]),
];

#[test]
fn musterfaelle() {
    let mut z = Zufall(0x4d55_5354);
    for (name, zeilen) in MUSTERFAELLE {
        let zeilen: Vec<String> = zeilen.iter().map(|s| s.to_string()).collect();
        for (i, st) in [
            Stoerung { drehung: 0.0, perspektive: 0.0, unschaerfe: 0.0, rauschen: 0.0, licht: 0.0, jpeg: 95, breite_anteil: 0.8 },
            Stoerung { drehung: -7.0, perspektive: 0.03, unschaerfe: 1.0, rauschen: 5.0, licht: 0.4, jpeg: 60, breite_anteil: 0.6 },
            Stoerung { drehung: 9.0, perspektive: 0.05, unschaerfe: 0.6, rauschen: 7.0, licht: 0.3, jpeg: 45, breite_anteil: 0.5 },
        ].iter().enumerate() {
            let d = dokument(&zeilen, 12.0, &mut z);
            let bild = kamerabild(&d, st, &mut z);
            let t = lies_bild(&bild.px, bild.w as u32, bild.h as u32, bild.w as u32);
            if t.is_none() { speichern(&bild, &format!("muster-{name}-{i}.png")); }
            let t = t.unwrap_or_else(|| panic!("{name} (Variante {i}) nicht erkannt"));
            assert_eq!(t.zeilen, zeilen, "{name} {i}");
        }
    }
    // Felder des deutschen Reisepass-Musters
    let r: Vec<&str> = MUSTERFAELLE[2].1.to_vec();
    let f = felder(MrzFormat::Td3, &r);
    assert_eq!((f.dokumenttyp.as_str(), f.ausstellerstaat.as_str(), f.name.as_str(), f.vornamen.as_str()), ("P", "D", "MUSTERMANN", "ERIKA"));
    assert_eq!((f.nummer.as_str(), f.staatsangehoerigkeit.as_str(), f.geburtsdatum.as_str(), f.geschlecht.as_str(), f.ablaufdatum.as_str()), ("C01X00T47", "D", "640812", "F", "270228"));
}

/// TD2 und Visa (MRV-A, MRV-B) nach den ICAO-Beispielen.
#[test]
fn weitere_formate() {
    let faelle: [(&[&str], MrzFormat); 3] = [
        (&["I<UTOERIKSSON<<ANNA<MARIA<<<<<<<<<<<", "D231458907UTO7408122F1204159<<<<<<<6"], MrzFormat::Td2),
        (&["V<UTOERIKSSON<<ANNA<MARIA<<<<<<<<<<<<<<<<<<<", "L8988901C4XXX4009078F96121096ZE184226B<<<<<<"], MrzFormat::MrvA),
        (&["V<UTOERIKSSON<<ANNA<MARIA<<<<<<<<<<<", "L8988901C4XXX4009078F9612109<<<<<<<<"], MrzFormat::MrvB),
    ];
    let mut z = Zufall(0x7d2);
    for (zeilen, format) in faelle {
        let zeilen: Vec<String> = zeilen.iter().map(|s| s.to_string()).collect();
        for st in [
            Stoerung { drehung: 0.0, perspektive: 0.0, unschaerfe: 0.0, rauschen: 0.0, licht: 0.0, jpeg: 95, breite_anteil: 0.8 },
            Stoerung { drehung: -6.0, perspektive: 0.03, unschaerfe: 0.9, rauschen: 6.0, licht: 0.3, jpeg: 55, breite_anteil: 0.6 },
        ] {
            let bild = kamerabild(&dokument(&zeilen, 12.0, &mut z), &st, &mut z);
            let t = lies_bild(&bild.px, bild.w as u32, bild.h as u32, bild.w as u32).unwrap_or_else(|| panic!("{} nicht erkannt", format.name()));
            assert_eq!((t.zeilen.clone(), t.format), (zeilen.clone(), format));
        }
    }
    let f = felder(MrzFormat::MrvA, &["V<UTOERIKSSON<<ANNA<MARIA<<<<<<<<<<<<<<<<<<<", "L8988901C4XXX4009078F96121096ZE184226B<<<<<<"]);
    assert_eq!((f.dokumenttyp.as_str(), f.nummer.as_str(), f.staatsangehoerigkeit.as_str(), f.optionale_daten.as_str()), ("V", "L8988901C", "XXX", "6ZE184226B"));
    let f = felder(MrzFormat::Td2, &["I<UTOERIKSSON<<ANNA<MARIA<<<<<<<<<<<", "D231458907UTO7408122F1204159<<<<<<<6"]);
    assert_eq!((f.nummer.as_str(), f.geburtsdatum.as_str(), f.ablaufdatum.as_str()), ("D23145890", "740812", "120415"));
}

/// Hochkant gehaltene Kamera: Bild um 90°, 180° und 270° gedreht.
#[test]
fn gedrehte_bilder() {
    let mut z = Zufall(0x90);
    for td1 in [false, true] {
        let zeilen = if td1 { td1_zufall(&mut z) } else { td3_zufall(&mut z) };
        let st = Stoerung { drehung: 4.0, perspektive: 0.02, unschaerfe: 0.7, rauschen: 4.0, licht: 0.2, jpeg: 70, breite_anteil: 0.7 };
        let b = kamerabild(&dokument(&zeilen, 12.0, &mut z), &st, &mut z);
        for viertel in 1..4 {
            let (w, h) = if viertel == 2 { (b.w, b.h) } else { (b.h, b.w) };
            let mut px = vec![0u8; w * h];
            for y in 0..b.h { for x in 0..b.w {
                let (nx, ny) = match viertel { 1 => (b.h - 1 - y, x), 2 => (b.w - 1 - x, b.h - 1 - y), _ => (y, b.w - 1 - x) };
                px[ny * w + nx] = b.px[y * b.w + x];
            } }
            let t = lies_bild(&px, w as u32, h as u32, w as u32);
            if t.is_none() { speichern(&Grau { w, h, px: px.clone() }, &format!("gedreht-{}.png", viertel * 90)); }
            let t = t.unwrap_or_else(|| panic!("{}° nicht erkannt", viertel * 90));
            assert_eq!(t.zeilen, zeilen, "{}°", viertel * 90);
        }
    }
}

#[test]
fn kamerafolge() {
    let mut z = Zufall(0xca3e_0001);
    let zeilen = td3_zufall(&mut z);
    let d = dokument(&zeilen, 12.0, &mut z);
    let mut leser = MrzLeser::new();
    let mut erg = None;
    for i in 0..6 {
        let st = Stoerung { drehung: 3.0 + i as f32, perspektive: 0.03, unschaerfe: 1.2, rauschen: 8.0, licht: 0.4, jpeg: 50, breite_anteil: 0.55 };
        let bild = kamerabild(&d, &st, &mut z);
        if let Some(t) = leser.bild(&bild.px, bild.w as u32, bild.h as u32, bild.w as u32) { erg = Some((i, t)); break; }
    }
    let (i, t) = erg.expect("Kamerafolge ohne Treffer");
    assert!(i >= 1, "mindestens zwei Bilder");
    assert_eq!(t.zeilen, zeilen);
}

#[test]
fn falsche_bilder_ohne_treffer() {
    // Text ohne MRZ, leeres Bild, Rauschen
    let mut z = Zufall(7);
    let leer = Grau { w: 640, h: 480, px: vec![200; 640 * 480] };
    assert!(lies_bild(&leer.px, 640, 480, 640).is_none());
    let rausch = Grau { w: 640, h: 480, px: (0..640 * 480).map(|_| z.int(0, 255) as u8).collect() };
    assert!(lies_bild(&rausch.px, 640, 480, 640).is_none());
    // MRZ mit falscher Gesamtprüfziffer darf nicht gemeldet werden
    let mut zeilen = td3_zufall(&mut z);
    let mut l2: Vec<u8> = zeilen[1].clone().into_bytes();
    l2[43] = if l2[43] == b'9' { b'0' } else { l2[43] + 1 };
    zeilen[1] = String::from_utf8(l2).unwrap();
    let d = dokument(&zeilen, 12.0, &mut z);
    let bild = kamerabild(&d, &Stoerung { drehung: 2.0, perspektive: 0.0, unschaerfe: 0.0, rauschen: 2.0, licht: 0.0, jpeg: 90, breite_anteil: 0.8 }, &mut z);
    assert!(lies_bild(&bild.px, bild.w as u32, bild.h as u32, bild.w as u32).is_none());
}

#[test]
fn laufzeit() {
    let mut z = Zufall(0x7175);
    let zeilen = td3_zufall(&mut z);
    let d = dokument(&zeilen, 12.0, &mut z);
    let bild = kamerabild(&d, &Stoerung { drehung: 5.0, perspektive: 0.03, unschaerfe: 0.8, rauschen: 5.0, licht: 0.3, jpeg: 60, breite_anteil: 0.6 }, &mut z);
    let leer = Grau { w: 1280, h: 720, px: kamerabild(&dokument(&[" ".repeat(44), " ".repeat(44)], 12.0, &mut z), &Stoerung::zufall(&mut z), &mut z).px };
    // ungünstigster Fall: Zone sichtbar, aber Gesamtprüfziffer falsch – alle Ausweichversuche laufen
    let mut falsch = td3_zufall(&mut z);
    let mut l2 = falsch[1].clone().into_bytes();
    l2[43] = if l2[43] == b'9' { b'0' } else { l2[43] + 1 };
    falsch[1] = String::from_utf8(l2).unwrap();
    let ungueltig = kamerabild(&dokument(&falsch, 12.0, &mut z), &Stoerung { drehung: 5.0, perspektive: 0.03, unschaerfe: 0.8, rauschen: 5.0, licht: 0.3, jpeg: 60, breite_anteil: 0.6 }, &mut z);
    let mut zeiten = Vec::new();
    for b in [&bild, &leer, &ungueltig] {
        let t = std::time::Instant::now();
        let runden = 5;
        for _ in 0..runden { std::hint::black_box(lies_bild(&b.px, 1280, 720, 1280)); }
        zeiten.push(t.elapsed().as_secs_f64() * 1000.0 / runden as f64);
    }
    println!("Laufzeit 1280×720: mit MRZ {:.1} ms, ohne MRZ {:.1} ms, MRZ mit falscher Prüfziffer {:.1} ms", zeiten[0], zeiten[1], zeiten[2]);
    if !cfg!(debug_assertions) { assert!(zeiten[0] < 150.0 && zeiten[1] < 150.0); }
}

/// Echte Musterbilder: testdata/mrz/<Bild> mit <Bild>.txt (erwartete Zeilen).
#[test]
fn musterbilder() {
    let Ok(dir) = std::fs::read_dir("testdata/mrz") else { return };
    let mut gesamt = 0;
    let mut richtig = 0;
    let mut leer = 0;
    for e in dir.flatten() {
        let p = e.path();
        let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
        if !matches!(ext.as_str(), "jpg" | "jpeg" | "png") { continue; }
        let erwartet_pfad = p.with_extension(format!("{ext}.txt"));
        let Ok(erwartet) = std::fs::read_to_string(&erwartet_pfad) else { continue };
        let erwartet: Vec<String> = erwartet.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
        let ohne = erwartet == ["-"];
        let g = image::open(&p).unwrap().to_luma8();
        let t0 = std::time::Instant::now();
        let t = lies_bild(g.as_raw(), g.width(), g.height(), g.width());
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        if ohne {
            leer += 1;
            assert!(t.is_none(), "FALSCHER TREFFER in {name}: {:?}", t.map(|t| t.zeilen));
            println!("ok     (ohne MRZ) {name} ({ms:.0} ms)");
            continue;
        }
        gesamt += 1;
        match t {
            Some(t) if t.zeilen == erwartet => { richtig += 1; println!("ok     {name} ({}×{}, {ms:.0} ms)", g.width(), g.height()); }
            Some(t) => panic!("FALSCH {name}: {:?}", t.zeilen),
            None => println!("nichts {name} ({}×{}, {ms:.0} ms)", g.width(), g.height()),
        }
    }
    println!("Musterbilder: {richtig} von {gesamt} erkannt, {leer} Bilder ohne MRZ ohne Treffer");
}

/// TD1-Zeilen mit Prüfziffern (ICAO 9303 Teil 5): Code, Staat, Nummer, Optionales, Geburt, Geschlecht, Ablauf, Nationalität, Name.
fn td1_aus(code: &str, staat: &str, nummer: &str, geburt: &str, geschlecht: &str, ablauf: &str, nat: &str, name: &str) -> Vec<String> {
    let n = fuell(nummer, 9);
    let l1 = format!("{}{}{n}{}{}", fuell(code, 2), fuell(staat, 3), pz(&n), fuell("", 15));
    let l2a = format!("{geburt}{}{geschlecht}{ablauf}{}{}{}", pz(geburt), pz(ablauf), fuell(nat, 3), fuell("", 11));
    let gesamt = format!("{}{}{}{}", &l1[5..30], &l2a[0..7], &l2a[8..15], &l2a[18..29]);
    vec![l1, format!("{l2a}{}", pz(&gesamt)), fuell(name, 30)]
}

/// 14.30: Peruanischer DNI und Carné de Extranjería (beide ID-1-Karten mit dreizeiliger TD1-MRZ) – Lesbarkeit
/// mit synthetischen Musterbildern (erfundene Musterdaten, keine echten Personen). Ergebnis steht in der Ausgabe.
#[test]
fn peru_dni_und_carne() {
    let faelle: Vec<(&str, Vec<String>)> = vec![
        ("DNI Peru", td1_aus("I", "PER", "40123456", "800115", "M", "300601", "PER", "QUISPE<MAMANI<<JUAN<CARLOS")),
        ("DNI Peru, langer Name", td1_aus("I", "PER", "70654321", "951224", "F", "290310", "PER", "DE<LA<CRUZ<GUTIERREZ<<MARIA<FERNANDA")),
        ("Carné de Extranjería", td1_aus("I", "PER", "001234567", "640812", "F", "310228", "D", "MUSTERMANN<<ERIKA")),
    ];
    let mut z = Zufall(0x5045_5255);
    let n = anzahl().min(40);
    for (name, zeilen) in &faelle {
        let r: Vec<&str> = zeilen.iter().map(String::as_str).collect();
        assert!(pruefe(MrzFormat::Td1, &r), "{name}: Prüfziffern des Musters");
        // feste Aufnahmen: gerade, schräg mit Unschärfe, stark gedreht mit Rauschen
        for (i, st) in [
            Stoerung { drehung: 0.0, perspektive: 0.0, unschaerfe: 0.0, rauschen: 0.0, licht: 0.0, jpeg: 95, breite_anteil: 0.8 },
            Stoerung { drehung: -7.0, perspektive: 0.03, unschaerfe: 1.0, rauschen: 5.0, licht: 0.4, jpeg: 60, breite_anteil: 0.6 },
            Stoerung { drehung: 9.0, perspektive: 0.05, unschaerfe: 0.6, rauschen: 7.0, licht: 0.3, jpeg: 45, breite_anteil: 0.5 },
        ].iter().enumerate() {
            let d = dokument(zeilen, 12.0, &mut z);
            let bild = kamerabild(&d, st, &mut z);
            let t = lies_bild(&bild.px, bild.w as u32, bild.h as u32, bild.w as u32);
            if t.is_none() { speichern(&bild, &format!("peru-{name}-{i}.png")); }
            let t = t.unwrap_or_else(|| panic!("{name} (Aufnahme {i}) nicht erkannt"));
            assert_eq!(&t.zeilen, zeilen, "{name} {i}");
        }
        // zufällige Kameraaufnahmen
        let mut b = Bilanz::default();
        for i in 0..n {
            let d = dokument(zeilen, 12.0, &mut z);
            let st = Stoerung::zufall(&mut z);
            let bild = kamerabild(&d, &st, &mut z);
            pruefe_fall(zeilen, &bild, &mut b, &format!("peru-{i:03}"));
        }
        println!("14.30 {name}: feste Aufnahmen 3/3, zufällige {} von {n} erkannt, {} falsch, {} ohne Treffer", b.richtig, b.falsch, b.nichts);
        assert_eq!(b.falsch, 0, "{name}: falsch gelesen");
        assert!(b.richtig as f32 >= 0.9 * n as f32, "{name}: Quote {}/{n}", b.richtig);
    }
    // Felder: zwei Nachnamen (Apellido paterno und materno) landen gemeinsam im Namen
    let r: Vec<&str> = faelle[0].1.iter().map(String::as_str).collect();
    let f = felder(MrzFormat::Td1, &r);
    assert_eq!((f.name.as_str(), f.vornamen.as_str(), f.nummer.as_str(), f.staatsangehoerigkeit.as_str()), ("QUISPE MAMANI", "JUAN CARLOS", "40123456", "PER"));
    let r: Vec<&str> = faelle[2].1.iter().map(String::as_str).collect();
    let f = felder(MrzFormat::Td1, &r);
    assert_eq!((f.ausstellerstaat.as_str(), f.nummer.as_str(), f.staatsangehoerigkeit.as_str()), ("PER", "001234567", "D"));
}
