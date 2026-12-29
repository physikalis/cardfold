//! Fest eingebaute Kartenmotive: eigene Zeichnungen (Verläufe, Muster, Formen) aus `data/motive`, gepackt in
//! `data/motive.paket` (Aufbau: `data/motive_packen.py`). Motive mit Bildmarken oder Schriftzügen sind nicht dabei;
//! sie liegen nur lokal in `data/logos` und haben Vorrang, wenn es sie gibt.
use base64::Engine;
use std::io::Read;

const PAKET: &[u8] = include_bytes!("../data/motive.paket");
/// Obergrenze je Block, damit ein beschädigtes Paket nicht den Speicher füllt.
const GRENZE: u64 = 16 << 20;

struct Leser<'a> { b: &'a [u8], i: usize }

impl<'a> Leser<'a> {
    fn nimm(&mut self, n: usize) -> Option<&'a [u8]> {
        let s = self.b.get(self.i..self.i.checked_add(n)?)?;
        self.i += n;
        Some(s)
    }
    fn u16(&mut self) -> Option<usize> { self.nimm(2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize) }
    fn u32(&mut self) -> Option<usize> { self.nimm(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize) }
    fn text(&mut self) -> Option<&'a str> { let n = self.u16()?; std::str::from_utf8(self.nimm(n)?).ok() }
}

/// Gepackte Blöcke mit Bankname.
fn bloecke() -> Option<Vec<(&'static str, &'static [u8])>> {
    let mut l = Leser { b: PAKET, i: 0 };
    if l.nimm(8)? != b"CFMOTIV1" { return None; }
    let n = l.u32()?;
    let namen: Vec<&'static str> = (0..n).map(|_| l.text()).collect::<Option<_>>()?;
    namen.into_iter().map(|b| { let k = l.u32()?; Some((b, l.nimm(k)?)) }).collect()
}

/// Inhalt eines Blocks: Motivname und SVG.
fn auspacken(block: &[u8]) -> Option<Vec<(String, Vec<u8>)>> {
    let mut roh = vec![];
    flate2::read::DeflateDecoder::new(block).take(GRENZE).read_to_end(&mut roh).ok()?;
    let mut l = Leser { b: &roh, i: 0 };
    let mut out: Vec<(String, Vec<u8>)> = vec![];
    while l.i < roh.len() {
        let name = l.text()?.to_string();
        let n = l.u32()?;
        let t = if n == u32::MAX as usize { let k = l.u16()?; out.get(k)?.1.clone() } else { l.nimm(n)?.to_vec() };
        out.push((name, t));
    }
    Some(out)
}

/// SVG-Text eines eingebauten Motivs (Name ohne `.svg`).
pub fn svg(name: &str) -> Option<Vec<u8>> {
    let bank = name.split(" motiv").next()?;
    let (_, block) = bloecke()?.into_iter().find(|(b, _)| *b == bank)?;
    auspacken(block)?.into_iter().find(|(n, _)| n == name).map(|(_, t)| t)
}

/// Eingebautes Motiv als Bildquelle für die Karte (data:-Adresse).
pub fn quelle(name: &str) -> Option<String> {
    svg(name).map(|t| format!("data:image/svg+xml;base64,{}", base64::engine::general_purpose::STANDARD.encode(t)))
}

/// Namen aller eingebauten Motive.
#[allow(dead_code)]
pub fn namen() -> Vec<String> {
    bloecke().unwrap_or_default().iter().flat_map(|(_, b)| auspacken(b).unwrap_or_default()).map(|(n, _)| n).collect()
}
