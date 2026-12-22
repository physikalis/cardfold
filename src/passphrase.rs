//! Passphrasen aus eingebauten Wortlisten (wie Diceware): Wörter gleichverteilt aus dem Zufall des Betriebssystems,
//! ohne Internetverbindung. Gemeinsam für PC und Handy (dort per `#[path]` eingebunden).
//! Quellen und Lizenzen der Listen: data/Wortlisten Lizenz.txt.

use std::sync::OnceLock;

const DE: &str = include_str!("../data/wortliste_de.txt");
const EN: &str = include_str!("../data/wortliste_en.txt");

pub const WOERTER_MIN: usize = 3;
pub const WOERTER_MAX: usize = 10;
pub const WOERTER_STANDARD: usize = 5;
pub const TRENNER_STANDARD: &str = "-";

fn liste(text: &'static str, zelle: &'static OnceLock<Vec<&'static str>>) -> &'static [&'static str] {
    zelle.get_or_init(|| text.lines().map(str::trim).filter(|w| !w.is_empty()).collect())
}

/// Wortliste zur Oberflächensprache: Deutsch für „de“, sonst die englische EFF-Liste.
pub fn wortliste(sprache: &str) -> &'static [&'static str] {
    static D: OnceLock<Vec<&'static str>> = OnceLock::new();
    static E: OnceLock<Vec<&'static str>> = OnceLock::new();
    if sprache.starts_with("de") { liste(DE, &D) } else { liste(EN, &E) }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Optionen {
    pub woerter: usize,
    pub trenner: String,
    /// Großbuchstabe am Wortanfang
    pub gross: bool,
    /// Eine Ziffer 0–9 ans Ende
    pub ziffer: bool,
}

impl Default for Optionen {
    fn default() -> Self { Optionen { woerter: WOERTER_STANDARD, trenner: TRENNER_STANDARD.into(), gross: false, ziffer: false } }
}

/// Gleichverteilte Zahl in 0..n aus dem Zufall des Betriebssystems (Verwerfungsmethode, keine Modulo-Verzerrung).
pub fn zufall_unter(n: usize) -> usize {
    assert!(n > 0);
    let n = n as u64;
    let grenze = u64::MAX - (u64::MAX % n);
    loop {
        let mut b = [0u8; 8];
        getrandom::fill(&mut b).expect("Zufallsquelle des Betriebssystems");
        let v = u64::from_le_bytes(b);
        if v < grenze { return (v % n) as usize; }
    }
}

fn gross_anfang(w: &str) -> String {
    let mut c = w.chars();
    match c.next() { Some(f) => f.to_uppercase().chain(c).collect(), None => String::new() }
}

/// Neue Passphrase aus `liste`.
pub fn erzeugen(liste: &[&str], o: &Optionen) -> String {
    if liste.is_empty() { return String::new(); }
    let n = o.woerter.clamp(1, 64);
    let mut teile: Vec<String> = (0..n).map(|_| {
        let w = liste[zufall_unter(liste.len())];
        if o.gross { gross_anfang(w) } else { w.to_string() }
    }).collect();
    if o.ziffer { if let Some(l) = teile.last_mut() { l.push(char::from(b'0' + zufall_unter(10) as u8)); } }
    teile.join(&o.trenner)
}

/// Entropie in bit: log2(Listenlänge) × Wortanzahl, dazu log2(10) für die Ziffer. Großschreibung und Trennzeichen sind
/// fest gewählt und zählen nicht (der Angreifer kennt das Verfahren).
pub fn entropie_bits(listenlaenge: usize, woerter: usize, ziffer: bool) -> f64 {
    if listenlaenge < 2 || woerter == 0 { return 0.0; }
    (listenlaenge as f64).log2() * woerter as f64 + if ziffer { 10f64.log2() } else { 0.0 }
}

/// Bit je Wort mit einer Nachkommastelle, Dezimaltrennzeichen nach Sprache („12,9“ bzw. „12.9“ im Englischen).
pub fn bits_text(listenlaenge: usize, sprache: &str) -> String {
    let s = format!("{:.1}", (listenlaenge.max(1) as f64).log2());
    if sprache.starts_with("en") { s } else { s.replace('.', ",") }
}

/// Stufe 0 sehr schwach … 4 sehr stark, dieselben Grenzen wie beim Zeichen-Generator.
pub fn stufe(bits: f64) -> usize {
    if bits < 28.0 { 0 } else if bits < 40.0 { 1 } else if bits < 60.0 { 2 } else if bits < 80.0 { 3 } else { 4 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn pruefen(l: &[&str], umlaute: bool) {
        assert!(l.len() >= 7776, "{} Wörter", l.len());
        let set: HashSet<&&str> = l.iter().collect();
        assert_eq!(set.len(), l.len(), "Dubletten");
        for w in l {
            let n = w.chars().count();
            assert!((3..=9).contains(&n), "Länge: {w}");
            assert!(w.chars().all(|c| c.is_ascii_lowercase() || (umlaute && "äöüß".contains(c))), "Zeichen: {w}");
        }
    }

    #[test]
    fn wortlisten_sauber() {
        pruefen(wortliste("de"), true);
        let en = wortliste("en");
        assert!(en.len() > 7700, "{}", en.len());
        assert!(en.iter().all(|w| (3..=9).contains(&w.len()) && w.chars().all(|c| c.is_ascii_lowercase())));
        assert_eq!(wortliste("es").len(), en.len());
        // Stichprobe: keine anstößigen oder abwertenden Wörter
        for w in ["arsch", "idiot", "endsieg", "busen", "mulatte", "kotzen", "dirne"] { assert!(!wortliste("de").contains(&w), "{w}"); }
    }

    #[test]
    fn aufbau() {
        let l = ["alpha", "äpfel", "gamma"];
        let o = Optionen { woerter: 4, trenner: ".".into(), gross: true, ziffer: true };
        let p = erzeugen(&l, &o);
        let teile: Vec<&str> = p.split('.').collect();
        assert_eq!(teile.len(), 4);
        for (i, t) in teile.iter().enumerate() {
            let w = if i == 3 { &t[..t.len() - 1] } else { t };
            assert!(["Alpha", "Äpfel", "Gamma"].contains(&w), "{p}");
        }
        assert!(p.chars().last().unwrap().is_ascii_digit());
        let o = Optionen::default();
        let p = erzeugen(&l, &o);
        assert_eq!(p.split('-').count(), 5);
        assert!(p.split('-').all(|w| l.contains(&w)));
    }

    #[test]
    fn entropie() {
        assert!((entropie_bits(7776, 5, false) - 64.62).abs() < 0.01);
        assert!((entropie_bits(7776, 5, true) - 67.94).abs() < 0.01);
        assert_eq!(entropie_bits(1, 5, false), 0.0);
        assert_eq!(stufe(entropie_bits(7977, 3, false)), 1, "3 Wörter = 38,9 bit");
        assert_eq!(stufe(entropie_bits(7977, 4, false)), 2);
        assert_eq!(stufe(entropie_bits(7977, 5, false)), 3);
        assert_eq!(stufe(entropie_bits(7977, 7, false)), 4);
        assert_eq!(bits_text(7776, "de"), "12,9");
        assert_eq!(bits_text(7776, "en"), "12.9");
    }

    #[test]
    fn gleichverteilt() {
        // 60 000 Ziehungen aus 6: jede Zahl etwa 10 000 Mal (Abweichung weit unter 5 %).
        let mut z = [0usize; 6];
        for _ in 0..60_000 { z[zufall_unter(6)] += 1; }
        for n in z { assert!((9_500..=10_500).contains(&n), "{z:?}"); }
        // Grenzfälle
        assert_eq!(zufall_unter(1), 0);
        let l = wortliste("de");
        let a = erzeugen(l, &Optionen::default());
        let b = erzeugen(l, &Optionen::default());
        assert_ne!(a, b, "zwei Passphrasen hintereinander gleich");
    }
}
