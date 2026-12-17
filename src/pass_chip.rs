//! Chip elektronischer Reisepässe (eMRTD) lesen, nach ICAO Doc 9303 Teil 10 (Dateien) und Teil 11 (Zugang):
//! Basic Access Control (BAC) mit dem Schlüssel aus der MRZ (Passnummer, Geburtsdatum, Ablaufdatum),
//! danach Secure Messaging mit 3DES (2 Schlüssel, CBC) und Retail-MAC (ISO/IEC 9797-1, Algorithmus 3),
//! gelesen werden DG1 (MRZ) und DG2 (Gesichtsbild, JPEG oder JPEG 2000).
//!
//! Plattformneutral und ohne Gerätezugriff: Die Gegenstelle ist ein [`Kartenleser`], der nur APDUs
//! überträgt (Android: `IsoDep.transceive` über JNI; Tests: die Chip-Simulation unten).
//!
//! Nicht umgesetzt: PACE (Pässe, die nur PACE kennen, lehnen BAC ab; die Meldung sagt das),
//! Passive Authentication (Signaturprüfung von EF.SOD) und Chip-/Active Authentication.
//! Beim deutschen Personalausweis und beim eAT gibt der Chip ohne Berechtigungszertifikat nichts heraus;
//! die Oberfläche bietet „Chip lesen“ deshalb nur bei Reisepässen an.

use des::cipher::generic_array::GenericArray;
use des::cipher::{BlockDecrypt, BlockEncrypt, KeyInit};
use des::{Des, TdesEde2};
use sha1::{Digest, Sha1};

/// Überträgt eine Befehls-APDU und liefert die Antwort samt Statuswort (SW1 SW2 am Ende).
pub trait Kartenleser {
    fn uebertragen(&mut self, apdu: &[u8]) -> Result<Vec<u8>, String>;
}

/// Fehler beim Lesen; `schluessel()` nennt den Text in data/l10n.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChipFehler {
    /// Übertragung abgebrochen (Pass zu früh entfernt, Verbindung verloren).
    Verbindung(String),
    /// Keine eMRTD-Anwendung auf dem Chip (kein Reisepass).
    KeinPass,
    /// Zugang abgelehnt: MRZ-Daten passen nicht (oder der Pass verlangt PACE).
    Zugang,
    /// Prüfsumme (MAC) einer gesicherten Antwort falsch.
    Sicherung,
    /// Datei nicht lesbar bzw. Daten unvollständig.
    Daten(String),
}

impl ChipFehler {
    pub fn schluessel(&self) -> &'static str {
        match self {
            ChipFehler::Verbindung(_) => "chipErrLink",
            ChipFehler::KeinPass => "chipErrNoPassport",
            ChipFehler::Zugang => "chipErrAccess",
            ChipFehler::Sicherung => "chipErrSecure",
            ChipFehler::Daten(_) => "chipErrData",
        }
    }
}

impl std::fmt::Display for ChipFehler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ChipFehler::Verbindung(s) => write!(f, "Verbindung zum Chip unterbrochen: {s}"),
            ChipFehler::KeinPass => write!(f, "keine Reisepass-Anwendung auf dem Chip"),
            ChipFehler::Zugang => write!(f, "Zugang (BAC) abgelehnt"),
            ChipFehler::Sicherung => write!(f, "Prüfsumme der gesicherten Antwort falsch"),
            ChipFehler::Daten(s) => write!(f, "Daten unvollständig: {s}"),
        }
    }
}

// ---- Bausteine: Prüfziffer, SHA-1, Schlüsselableitung, 3DES, Retail-MAC ------------------------

/// Prüfziffer nach ICAO 9303 (Gewichte 7-3-1) als ASCII-Ziffer.
fn pruefziffer(s: &str) -> char {
    let w = [7u32, 3, 1];
    let summe: u32 = s.bytes().enumerate().map(|(i, c)| {
        let v = match c { b'0'..=b'9' => (c - b'0') as u32, b'A'..=b'Z' => (c - b'A') as u32 + 10, _ => 0 };
        v * w[i % 3]
    }).sum();
    (b'0' + (summe % 10) as u8) as char
}

/// Datum als JJMMTT aus „TT.MM.JJJJ“, „TTMMJJJJ“ oder schon „JJMMTT“.
pub fn jjmmtt(datum: &str) -> Option<String> {
    let z: String = datum.chars().filter(|c| c.is_ascii_digit()).collect();
    let teile: Vec<&str> = datum.split(['.', '/', '-']).map(str::trim).filter(|s| !s.is_empty()).collect();
    if teile.len() == 3 && teile[2].len() == 4 && teile[0].len() <= 2 && teile[1].len() <= 2 {
        return Some(format!("{}{:0>2}{:0>2}", &teile[2][2..], teile[1], teile[0]));
    }
    match z.len() {
        6 if !datum.contains('.') => Some(z),
        8 => Some(format!("{}{}{}", &z[6..8], &z[2..4], &z[0..2])),
        _ => None,
    }
}

/// MRZ-Information für den BAC-Schlüssel: Dokumentnummer (mindestens 9 Zeichen, mit „<“ aufgefüllt)
/// samt Prüfziffer, Geburtsdatum samt Prüfziffer, Ablaufdatum samt Prüfziffer (Teil 11, 9.7.1).
pub fn mrz_info(nummer: &str, geburt_jjmmtt: &str, ablauf_jjmmtt: &str) -> String {
    let mut n: String = nummer.to_uppercase().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '<').collect();
    while n.len() < 9 { n.push('<'); }
    format!("{n}{}{geburt_jjmmtt}{}{ablauf_jjmmtt}{}", pruefziffer(&n), pruefziffer(geburt_jjmmtt), pruefziffer(ablauf_jjmmtt))
}

/// Ungerade Parität je Byte (DES-Schlüssel).
fn paritaet(k: &mut [u8]) {
    for b in k {
        let ohne = *b & 0xFE;
        *b = ohne | ((ohne.count_ones() as u8 + 1) & 1);
    }
}

/// Schlüsselableitung nach Teil 11, 9.7.1: SHA-1(seed ‖ c), 16 Byte, Parität angepasst; c = 1 Verschlüsselung, 2 MAC.
pub fn ableiten(seed: &[u8], c: u32) -> [u8; 16] {
    let mut h = Sha1::new();
    h.update(seed);
    h.update(c.to_be_bytes());
    let d = h.finalize();
    let mut k = [0u8; 16];
    k.copy_from_slice(&d[..16]);
    paritaet(&mut k);
    k
}

/// Seed aus der MRZ-Information: die ersten 16 Byte von SHA-1.
pub fn seed(mrz_info: &str) -> [u8; 16] {
    let d = Sha1::digest(mrz_info.as_bytes());
    let mut s = [0u8; 16];
    s.copy_from_slice(&d[..16]);
    s
}

/// Grundschlüssel K_Enc und K_MAC für BAC.
pub fn bac_schluessel(mrz_info: &str) -> ([u8; 16], [u8; 16]) {
    let s = seed(mrz_info);
    (ableiten(&s, 1), ableiten(&s, 2))
}

/// Auffüllen nach ISO/IEC 9797-1, Verfahren 2 (0x80, dann Nullen bis zum Vielfachen von 8).
pub fn polster(d: &[u8]) -> Vec<u8> {
    let mut v = d.to_vec();
    v.push(0x80);
    while v.len() % 8 != 0 { v.push(0); }
    v
}

fn entpolster(d: &[u8]) -> Result<Vec<u8>, ChipFehler> {
    let ende = d.iter().rposition(|&b| b != 0).ok_or_else(|| ChipFehler::Daten("Polster".into()))?;
    if d[ende] != 0x80 { return Err(ChipFehler::Daten("Polster".into())); }
    Ok(d[..ende].to_vec())
}

/// 3DES (zwei Schlüssel, EDE) im CBC-Modus mit Null-IV; Länge muss ein Vielfaches von 8 sein.
pub fn tdes_cbc(k: &[u8; 16], daten: &[u8], verschluesseln: bool) -> Vec<u8> {
    let c = TdesEde2::new_from_slice(k).expect("Schlüssellänge");
    let mut iv = [0u8; 8];
    let mut aus = Vec::with_capacity(daten.len());
    for blk in daten.chunks(8) {
        let mut b = [0u8; 8];
        b[..blk.len()].copy_from_slice(blk);
        if verschluesseln {
            for i in 0..8 { b[i] ^= iv[i]; }
            let mut g = GenericArray::clone_from_slice(&b);
            c.encrypt_block(&mut g);
            iv.copy_from_slice(&g);
            aus.extend_from_slice(&g);
        } else {
            let mut g = GenericArray::clone_from_slice(&b);
            c.decrypt_block(&mut g);
            for i in 0..8 { g[i] ^= iv[i]; }
            iv = b;
            aus.extend_from_slice(&g);
        }
    }
    aus
}

/// Retail-MAC (ISO/IEC 9797-1, MAC-Algorithmus 3 mit DES) über bereits gepolsterte Daten.
pub fn retail_mac(k: &[u8; 16], gepolstert: &[u8]) -> [u8; 8] {
    let a = Des::new_from_slice(&k[..8]).expect("Schlüssel");
    let b = Des::new_from_slice(&k[8..]).expect("Schlüssel");
    let mut h = [0u8; 8];
    for blk in gepolstert.chunks(8) {
        for i in 0..blk.len() { h[i] ^= blk[i]; }
        let mut g = GenericArray::clone_from_slice(&h);
        a.encrypt_block(&mut g);
        h.copy_from_slice(&g);
    }
    let mut g = GenericArray::clone_from_slice(&h);
    b.decrypt_block(&mut g);
    a.encrypt_block(&mut g);
    h.copy_from_slice(&g);
    h
}

// ---- BER-TLV ---------------------------------------------------------------------------------

/// Kopf eines TLV-Objekts: (Tag, Länge des Kopfs, Länge des Werts).
pub fn tlv_kopf(d: &[u8]) -> Option<(u32, usize, usize)> {
    let mut i = 0;
    let mut tag = *d.first()? as u32;
    i += 1;
    if tag & 0x1F == 0x1F {
        loop {
            let b = *d.get(i)?;
            tag = (tag << 8) | b as u32;
            i += 1;
            if b & 0x80 == 0 { break; }
        }
    }
    let l0 = *d.get(i)?;
    i += 1;
    let laenge = match l0 {
        0..=0x7F => l0 as usize,
        0x81 => { i += 1; *d.get(i - 1)? as usize }
        0x82 => { i += 2; ((*d.get(i - 2)? as usize) << 8) | *d.get(i - 1)? as usize }
        0x83 => { i += 3; ((*d.get(i - 3)? as usize) << 16) | ((*d.get(i - 2)? as usize) << 8) | *d.get(i - 1)? as usize }
        _ => return None,
    };
    Some((tag, i, laenge))
}

/// Alle TLV-Objekte einer Ebene als (Tag, Wert, ganzes Objekt).
fn tlv_liste(mut d: &[u8]) -> Vec<(u32, &[u8], &[u8])> {
    let mut v = vec![];
    while !d.is_empty() && d[0] != 0x00 && d[0] != 0xFF {
        let Some((tag, k, l)) = tlv_kopf(d) else { break };
        if k + l > d.len() { break; }
        v.push((tag, &d[k..k + l], &d[..k + l]));
        d = &d[k + l..];
    }
    v
}

/// Wert unter einem Pfad verschachtelter Tags.
fn tlv_pfad<'a>(d: &'a [u8], pfad: &[u32]) -> Option<&'a [u8]> {
    let (erstes, rest) = pfad.split_first()?;
    let (_, w, _) = tlv_liste(d).into_iter().find(|(t, _, _)| t == erstes)?;
    if rest.is_empty() { Some(w) } else { tlv_pfad(w, rest) }
}

fn laenge_kodieren(v: &mut Vec<u8>, n: usize) {
    if n < 0x80 { v.push(n as u8); } else if n < 0x100 { v.extend([0x81, n as u8]); } else { v.extend([0x82, (n >> 8) as u8, n as u8]); }
}

/// TLV-Objekt zusammensetzen (Tag als 1 bis 3 Byte).
pub fn tlv(tag: u32, wert: &[u8]) -> Vec<u8> {
    let mut v = vec![];
    if tag > 0xFFFF { v.push((tag >> 16) as u8); }
    if tag > 0xFF { v.push((tag >> 8) as u8); }
    v.push(tag as u8);
    laenge_kodieren(&mut v, wert.len());
    v.extend_from_slice(wert);
    v
}

fn sw_von(a: &[u8]) -> u16 { if a.len() < 2 { 0 } else { ((a[a.len() - 2] as u16) << 8) | a[a.len() - 1] as u16 } }

// ---- BAC und Secure Messaging ------------------------------------------------------------------

/// Gesicherte Sitzung nach BAC: Sitzungsschlüssel und Sendefolgezähler (SSC).
#[derive(Clone, Debug)]
pub struct Sitzung {
    pub ks_enc: [u8; 16],
    pub ks_mac: [u8; 16],
    pub ssc: u64,
}

/// Letzter Ablauf als Diagnose ohne Personendaten (Schritt, Statuswort, PACE angeboten), fürs Protokoll.
pub static DIAGNOSE: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

fn notiz(t: String) { if let Ok(mut d) = DIAGNOSE.lock() { if !d.is_empty() { d.push_str(" · "); } d.push_str(&t); } }

fn senden(l: &mut dyn Kartenleser, apdu: &[u8]) -> Result<Vec<u8>, ChipFehler> {
    let r = l.uebertragen(apdu).map_err(ChipFehler::Verbindung)?;
    if r.len() < 2 { return Err(ChipFehler::Verbindung("Antwort ohne Statuswort".into())); }
    Ok(r)
}

/// Gegenseitige Authentisierung nach Teil 11, 4.3 (BAC); `rnd_ifd` und `k_ifd` sind Zufallszahlen des Lesegeräts.
pub fn bac(l: &mut dyn Kartenleser, k_enc: &[u8; 16], k_mac: &[u8; 16], rnd_ifd: [u8; 8], k_ifd: [u8; 16]) -> Result<Sitzung, ChipFehler> {
    let r = senden(l, &[0x00, 0x84, 0x00, 0x00, 0x08])?;
    if sw_von(&r) != 0x9000 || r.len() != 10 { notiz(format!("GET CHALLENGE SW {:04X}, {} Byte", sw_von(&r), r.len())); return Err(ChipFehler::Zugang); }
    let mut rnd_ic = [0u8; 8];
    rnd_ic.copy_from_slice(&r[..8]);
    let mut s = Vec::with_capacity(32);
    s.extend_from_slice(&rnd_ifd);
    s.extend_from_slice(&rnd_ic);
    s.extend_from_slice(&k_ifd);
    let e_ifd = tdes_cbc(k_enc, &s, true);
    let m_ifd = retail_mac(k_mac, &polster(&e_ifd));
    let mut apdu = vec![0x00, 0x82, 0x00, 0x00, 0x28];
    apdu.extend_from_slice(&e_ifd);
    apdu.extend_from_slice(&m_ifd);
    apdu.push(0x28);
    let r = senden(l, &apdu)?;
    if sw_von(&r) != 0x9000 || r.len() != 42 { notiz(format!("EXTERNAL AUTHENTICATE SW {:04X}, {} Byte", sw_von(&r), r.len())); return Err(ChipFehler::Zugang); }
    let (e_ic, m_ic) = (&r[..32], &r[32..40]);
    if retail_mac(k_mac, &polster(e_ic)) != m_ic { notiz("MAC der Chip-Antwort falsch".into()); return Err(ChipFehler::Zugang); }
    let klar = tdes_cbc(k_enc, e_ic, false);
    if klar[..8] != rnd_ic || klar[8..16] != rnd_ifd { notiz("Zufallszahlen passen nicht".into()); return Err(ChipFehler::Zugang); }
    let mut seed = [0u8; 16];
    for i in 0..16 { seed[i] = k_ifd[i] ^ klar[16 + i]; }
    let mut ssc = [0u8; 8];
    ssc[..4].copy_from_slice(&rnd_ic[4..]);
    ssc[4..].copy_from_slice(&rnd_ifd[4..]);
    Ok(Sitzung { ks_enc: ableiten(&seed, 1), ks_mac: ableiten(&seed, 2), ssc: u64::from_be_bytes(ssc) })
}

impl Sitzung {
    /// Befehl schützen (Teil 11, 9.8.6): Kopf maskiert, Daten in DO'87', Le in DO'97', MAC in DO'8E'.
    pub fn schuetzen(&mut self, cla: u8, ins: u8, p1: u8, p2: u8, daten: &[u8], le: Option<u8>) -> Vec<u8> {
        let cla = cla | 0x0C;
        let kopf = polster(&[cla, ins, p1, p2]);
        let mut do87 = vec![];
        if !daten.is_empty() {
            let enc = tdes_cbc(&self.ks_enc, &polster(daten), true);
            let mut w = vec![0x01];
            w.extend(enc);
            do87 = tlv(0x87, &w);
        }
        let do97 = le.map(|le| vec![0x97, 0x01, le]).unwrap_or_default();
        self.ssc = self.ssc.wrapping_add(1);
        let mut n = self.ssc.to_be_bytes().to_vec();
        n.extend(&kopf);
        n.extend(&do87);
        n.extend(&do97);
        let cc = retail_mac(&self.ks_mac, &polster(&n));
        let mut koerper = do87;
        koerper.extend(do97);
        koerper.extend(tlv(0x8E, &cc));
        let mut apdu = vec![cla, ins, p1, p2, koerper.len() as u8];
        apdu.extend(koerper);
        apdu.push(0x00);
        apdu
    }

    /// Antwort prüfen und entschlüsseln: (Daten, Statuswort aus DO'99').
    pub fn entpacken(&mut self, antwort: &[u8]) -> Result<(Vec<u8>, u16), ChipFehler> {
        self.ssc = self.ssc.wrapping_add(1);
        let sw_aussen = sw_von(antwort);
        let koerper = &antwort[..antwort.len().saturating_sub(2)];
        if koerper.is_empty() {
            // Fehler ohne Sicherung (z. B. 6987/6988): die Sitzung ist damit beendet.
            return if sw_aussen == 0x9000 { Err(ChipFehler::Sicherung) } else { Ok((vec![], sw_aussen)) };
        }
        let teile = tlv_liste(koerper);
        let mut mac_daten = self.ssc.to_be_bytes().to_vec();
        let (mut do87, mut sw, mut cc) = (None, None, None);
        for (tag, wert, ganz) in &teile {
            match tag {
                0x87 => { do87 = Some(*wert); mac_daten.extend_from_slice(ganz); }
                0x99 => { if wert.len() == 2 { sw = Some(((wert[0] as u16) << 8) | wert[1] as u16); } mac_daten.extend_from_slice(ganz); }
                0x8E => cc = Some(*wert),
                _ => {}
            }
        }
        let cc = cc.ok_or(ChipFehler::Sicherung)?;
        if retail_mac(&self.ks_mac, &polster(&mac_daten))[..] != cc[..] { return Err(ChipFehler::Sicherung); }
        let daten = match do87 {
            Some(w) if w.first() == Some(&0x01) && (w.len() - 1) % 8 == 0 => entpolster(&tdes_cbc(&self.ks_enc, &w[1..], false))?,
            Some(_) => return Err(ChipFehler::Daten("DO'87'".into())),
            None => vec![],
        };
        Ok((daten, sw.unwrap_or(sw_aussen)))
    }

    /// Gesicherten Befehl senden und die Antwort entpacken.
    pub fn befehl(&mut self, l: &mut dyn Kartenleser, ins: u8, p1: u8, p2: u8, daten: &[u8], le: Option<u8>) -> Result<(Vec<u8>, u16), ChipFehler> {
        let apdu = self.schuetzen(0x00, ins, p1, p2, daten, le);
        let r = senden(l, &apdu)?;
        self.entpacken(&r)
    }

    /// Elementardatei (EF) über ihre Kennung wählen und ganz lesen (Länge aus dem TLV-Kopf).
    pub fn lies_datei(&mut self, l: &mut dyn Kartenleser, fid: [u8; 2]) -> Result<Vec<u8>, ChipFehler> {
        let (_, sw) = self.befehl(l, 0xA4, 0x02, 0x0C, &fid, None)?;
        if sw != 0x9000 { return Err(ChipFehler::Daten(format!("Datei {:02X}{:02X}: {sw:04X}", fid[0], fid[1]))); }
        let (mut daten, sw) = self.befehl(l, 0xB0, 0x00, 0x00, &[], Some(4))?;
        if sw != 0x9000 || daten.len() < 2 { return Err(ChipFehler::Daten(format!("Kopf {:02X}{:02X}: {sw:04X}", fid[0], fid[1]))); }
        // Kopf kann bei langen Tags bzw. Längen mehr als 4 Byte brauchen: nachlesen
        let gesamt = loop {
            if let Some((_, k, w)) = tlv_kopf(&daten) { break k + w; }
            if daten.len() >= 8 { return Err(ChipFehler::Daten("TLV-Kopf".into())); }
            let (t, _) = self.befehl(l, 0xB0, 0x00, daten.len() as u8, &[], Some(4))?;
            if t.is_empty() { return Err(ChipFehler::Daten("TLV-Kopf".into())); }
            daten.extend(t);
        };
        while daten.len() < gesamt {
            let off = daten.len();
            if off > 0x7FFF { return Err(ChipFehler::Daten("Datei zu groß".into())); }
            let n = (gesamt - off).min(0xDF);
            let (teil, sw) = self.befehl(l, 0xB0, (off >> 8) as u8, off as u8, &[], Some(n as u8))?;
            if (sw != 0x9000 && sw != 0x6282) || teil.is_empty() { return Err(ChipFehler::Daten(format!("Lesen bei {off}: {sw:04X}"))); }
            daten.extend(teil);
        }
        daten.truncate(gesamt);
        Ok(daten)
    }
}

// ---- Datengruppen ----------------------------------------------------------------------------

/// Art des Gesichtsbilds in DG2.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BildArt { Jpeg, Jpeg2000 }

#[derive(Clone, Debug)]
pub struct Gesichtsbild { pub art: BildArt, pub daten: Vec<u8> }

/// Ergebnis: MRZ aus DG1 (Zeilen), Gesichtsbild aus DG2 (falls lesbar).
#[derive(Clone, Debug, Default)]
pub struct ChipDaten {
    pub mrz: Vec<String>,
    pub foto: Option<Gesichtsbild>,
    /// DG2 fehlte oder war nicht lesbar (Grund für die Anzeige).
    pub foto_fehler: Option<String>,
}

/// DG1: Tag '61' → '5F1F' (MRZ als Zeichenfolge), aufgeteilt in Zeilen nach der Länge (TD1 90, TD2 72, TD3 88).
pub fn dg1_mrz(dg1: &[u8]) -> Result<Vec<String>, ChipFehler> {
    let m = tlv_pfad(dg1, &[0x61, 0x5F1F]).ok_or_else(|| ChipFehler::Daten("DG1".into()))?;
    let s = String::from_utf8_lossy(m).trim().to_string();
    let n = match s.len() { 90 => 30, 72 => 36, 88 => 44, _ => return Err(ChipFehler::Daten(format!("DG1: {} Zeichen", s.len()))) };
    Ok(s.as_bytes().chunks(n).map(|c| String::from_utf8_lossy(c).into_owned()).collect())
}

/// DG2: Gesichtsbild aus dem biometrischen Datenblock ('75' → '7F61' → '7F60' → '5F2E'/'7F2E', ISO/IEC 19794-5).
/// Das Bild beginnt an der JPEG- bzw. JPEG-2000-Signatur und reicht bis zum Ende des Blocks.
pub fn dg2_bild(dg2: &[u8]) -> Option<Gesichtsbild> {
    let block = tlv_pfad(dg2, &[0x75, 0x7F61, 0x7F60, 0x5F2E]).or_else(|| tlv_pfad(dg2, &[0x75, 0x7F61, 0x7F60, 0x7F2E])).unwrap_or(dg2);
    let finde = |muster: &[u8]| block.windows(muster.len()).position(|w| w == muster);
    let kandidaten = [
        (finde(&[0xFF, 0xD8, 0xFF]), BildArt::Jpeg),
        (finde(&[0x00, 0x00, 0x00, 0x0C, 0x6A, 0x50, 0x20, 0x20]), BildArt::Jpeg2000),
        (finde(&[0xFF, 0x4F, 0xFF, 0x51]), BildArt::Jpeg2000),
    ];
    let (pos, art) = kandidaten.iter().filter_map(|(p, a)| p.map(|p| (p, *a))).min_by_key(|(p, _)| *p)?;
    Some(Gesichtsbild { art, daten: block[pos..].to_vec() })
}

/// Ganzer Ablauf: Anwendung wählen, BAC, DG1 und DG2 lesen. Zufallszahlen aus dem Betriebssystem.
pub fn lies_pass(l: &mut dyn Kartenleser, nummer: &str, geburt_jjmmtt: &str, ablauf_jjmmtt: &str) -> Result<ChipDaten, ChipFehler> {
    let mut z = [0u8; 24];
    getrandom::fill(&mut z).map_err(|e| ChipFehler::Verbindung(e.to_string()))?;
    let mut rnd_ifd = [0u8; 8];
    let mut k_ifd = [0u8; 16];
    rnd_ifd.copy_from_slice(&z[..8]);
    k_ifd.copy_from_slice(&z[8..]);
    lies_pass_mit(l, nummer, geburt_jjmmtt, ablauf_jjmmtt, rnd_ifd, k_ifd)
}

/// Wie [`lies_pass`], mit vorgegebenen Zufallszahlen (für Tests).
pub fn lies_pass_mit(l: &mut dyn Kartenleser, nummer: &str, geburt: &str, ablauf: &str, rnd_ifd: [u8; 8], k_ifd: [u8; 16]) -> Result<ChipDaten, ChipFehler> {
    if let Ok(mut d) = DIAGNOSE.lock() { d.clear(); }
    // Nur zur Diagnose: EF.CardAccess (011C) im MF vorhanden = Chip bietet PACE an
    if let Ok(r) = senden(l, &[0x00, 0xA4, 0x02, 0x0C, 0x02, 0x01, 0x1C]) {
        notiz(if sw_von(&r) == 0x9000 { "EF.CardAccess vorhanden (PACE angeboten)".into() } else { format!("kein EF.CardAccess (SW {:04X})", sw_von(&r)) });
    }
    // eMRTD-Anwendung (AID A0 00 00 02 47 10 01)
    let r = senden(l, &[0x00, 0xA4, 0x04, 0x0C, 0x07, 0xA0, 0x00, 0x00, 0x02, 0x47, 0x10, 0x01])?;
    if sw_von(&r) != 0x9000 { return Err(ChipFehler::KeinPass); }
    let (k_enc, k_mac) = bac_schluessel(&mrz_info(nummer, geburt, ablauf));
    let mut s = bac(l, &k_enc, &k_mac, rnd_ifd, k_ifd)?;
    let mrz = dg1_mrz(&s.lies_datei(l, [0x01, 0x01])?)?;
    let (foto, foto_fehler) = match s.lies_datei(l, [0x01, 0x02]) {
        Ok(dg2) => match dg2_bild(&dg2) { Some(b) => (Some(b), None), None => (None, Some("DG2 ohne Bild".to_string())) },
        Err(e @ ChipFehler::Verbindung(_)) => return Err(e),
        Err(e) => (None, Some(e.to_string())),
    };
    Ok(ChipDaten { mrz, foto, foto_fehler })
}

// ---- Chip-Simulation (Gegenstelle für Tests) ----------------------------------------------------

/// Simulierter Pass-Chip mit Musterdaten: beantwortet SELECT (Anwendung), GET CHALLENGE, EXTERNAL AUTHENTICATE
/// und danach nur noch gesicherte SELECT/READ BINARY, prüft dabei jede MAC und den SSC wie ein echter Chip.
#[cfg(test)]
pub mod simulation {
    use super::*;

    pub struct ChipSim {
        k_enc: [u8; 16],
        k_mac: [u8; 16],
        pub rnd_ic: [u8; 8],
        pub k_ic: [u8; 16],
        pub dateien: Vec<([u8; 2], Vec<u8>)>,
        anwendung: bool,
        challenge: Option<[u8; 8]>,
        sitzung: Option<Sitzung>,
        gewaehlt: Option<usize>,
        /// Nach so vielen APDUs „reißt die Verbindung ab“ (Pass weggenommen).
        pub abbruch_nach: Option<usize>,
        /// Antwort-MAC verfälschen (Angriff bzw. Störung).
        pub mac_verfaelschen: bool,
        pub apdus: usize,
    }

    impl ChipSim {
        pub fn neu(nummer: &str, geburt: &str, ablauf: &str, dateien: Vec<([u8; 2], Vec<u8>)>) -> Self {
            let (k_enc, k_mac) = bac_schluessel(&mrz_info(nummer, geburt, ablauf));
            ChipSim { k_enc, k_mac, rnd_ic: [0x46, 0x08, 0xF9, 0x19, 0x88, 0x70, 0x22, 0x12],
                k_ic: [0x0B, 0x4F, 0x80, 0x32, 0x3E, 0xB3, 0x19, 0x1C, 0xB0, 0x49, 0x70, 0xCB, 0x40, 0x52, 0x79, 0x0B],
                dateien, anwendung: false, challenge: None, sitzung: None, gewaehlt: None, abbruch_nach: None, mac_verfaelschen: false, apdus: 0 }
        }

        /// Musterpass: DG1 mit der MRZ, DG2 mit einem Bild (JPEG bzw. JPEG 2000) im ISO/IEC-19794-5-Rahmen.
        pub fn musterpass(mrz: &[&str], bild: &[u8]) -> Vec<([u8; 2], Vec<u8>)> {
            let dg1 = tlv(0x61, &tlv(0x5F1F, mrz.concat().as_bytes()));
            // Gesichtsdatensatz: Kopf „FAC\0“ „010\0“, Länge, Anzahl; Datensatzkopf (20 Byte), Bildinfo (12 Byte), Bild
            let mut fac = b"FAC\0010\0".to_vec();
            let gesamt = 14 + 20 + 12 + bild.len();
            fac.extend((gesamt as u32).to_be_bytes());
            fac.extend(1u16.to_be_bytes());
            fac.extend(((20 + 12 + bild.len()) as u32).to_be_bytes());
            fac.extend([0u8; 16]);
            fac.extend([1, if bild.starts_with(&[0xFF, 0xD8]) { 0 } else { 1 }, 0, 60, 0, 80, 1, 2, 0, 0, 0, 0]);
            fac.extend_from_slice(bild);
            let bit = [tlv(0xA1, &[0x80, 0x02, 0x01, 0x01]), tlv(0x5F2E, &fac)].concat();
            let dg2 = tlv(0x75, &tlv(0x7F61, &[tlv(0x02, &[1]), tlv(0x7F60, &bit)].concat()));
            let com = tlv(0x60, &[tlv(0x5F01, b"0107"), tlv(0x5F36, b"040000"), tlv(0x5C, &[0x61, 0x75])].concat());
            vec![([0x01, 0x1E], com), ([0x01, 0x01], dg1), ([0x01, 0x02], dg2)]
        }

        fn antwort_gesichert(&mut self, daten: &[u8], sw: u16) -> Vec<u8> {
            let s = self.sitzung.as_mut().unwrap();
            s.ssc = s.ssc.wrapping_add(1);
            let mut koerper = vec![];
            if !daten.is_empty() {
                let mut w = vec![0x01];
                w.extend(tdes_cbc(&s.ks_enc, &polster(daten), true));
                koerper.extend(tlv(0x87, &w));
            }
            koerper.extend(tlv(0x99, &sw.to_be_bytes()));
            let mut n = s.ssc.to_be_bytes().to_vec();
            n.extend(&koerper);
            let mut cc = retail_mac(&s.ks_mac, &polster(&n));
            if self.mac_verfaelschen { cc[0] ^= 1; }
            koerper.extend(tlv(0x8E, &cc));
            koerper.extend(sw.to_be_bytes());
            koerper
        }

        /// Gesicherten Befehl prüfen: MAC über SSC ‖ maskierter Kopf ‖ DO'87' ‖ DO'97'; liefert (INS, P1, P2, Daten, Le).
        fn befehl_pruefen(&mut self, a: &[u8]) -> Option<(u8, u8, u8, Vec<u8>, Option<usize>)> {
            let s = self.sitzung.as_mut()?;
            if a.len() < 6 || a[0] & 0x0C != 0x0C { return None; }
            let lc = a[4] as usize;
            let koerper = a.get(5..5 + lc)?;
            s.ssc = s.ssc.wrapping_add(1);
            let mut n = s.ssc.to_be_bytes().to_vec();
            n.extend(polster(&a[..4]));
            let (mut daten, mut le, mut cc) = (vec![], None, None);
            for (tag, wert, ganz) in tlv_liste(koerper) {
                match tag {
                    0x87 => { n.extend_from_slice(ganz); daten = entpolster(&tdes_cbc(&s.ks_enc, &wert[1..], false)).ok()?; }
                    0x97 => { n.extend_from_slice(ganz); le = Some(if wert[0] == 0 { 256 } else { wert[0] as usize }); }
                    0x8E => cc = Some(wert.to_vec()),
                    _ => {}
                }
            }
            if retail_mac(&s.ks_mac, &polster(&n))[..] != cc?[..] { return None; }
            Some((a[1], a[2], a[3], daten, le))
        }
    }

    impl Kartenleser for ChipSim {
        fn uebertragen(&mut self, a: &[u8]) -> Result<Vec<u8>, String> {
            self.apdus += 1;
            if self.abbruch_nach.is_some_and(|n| self.apdus > n) { return Err("Tag was lost.".into()); }
            if self.sitzung.is_some() {
                let Some((ins, p1, p2, daten, le)) = self.befehl_pruefen(a) else {
                    // Fehler der Sicherung: Sitzung beenden, ungesicherte Antwort
                    self.sitzung = None;
                    return Ok(vec![0x69, 0x88]);
                };
                return Ok(match ins {
                    0xA4 if p1 == 0x02 => match self.dateien.iter().position(|(f, _)| f[..] == daten[..]) {
                        Some(i) => { self.gewaehlt = Some(i); self.antwort_gesichert(&[], 0x9000) }
                        None => self.antwort_gesichert(&[], 0x6A82),
                    },
                    0xB0 => {
                        let Some(i) = self.gewaehlt else { return Ok(self.antwort_gesichert(&[], 0x6986)) };
                        let off = ((p1 as usize & 0x7F) << 8) | p2 as usize;
                        let datei = self.dateien[i].1.clone();
                        if off >= datei.len() { return Ok(self.antwort_gesichert(&[], 0x6B00)); }
                        let n = le.unwrap_or(256).min(datei.len() - off);
                        let teil = datei[off..off + n].to_vec();
                        self.antwort_gesichert(&teil, 0x9000)
                    }
                    _ => self.antwort_gesichert(&[], 0x6D00),
                });
            }
            match (a.first(), a.get(1)) {
                (Some(0x00), Some(0xA4)) if a.get(2) == Some(&0x04) => {
                    self.anwendung = a.get(5..12) == Some(&[0xA0, 0x00, 0x00, 0x02, 0x47, 0x10, 0x01][..]);
                    Ok(if self.anwendung { vec![0x90, 0x00] } else { vec![0x6A, 0x82] })
                }
                (Some(0x00), Some(0x84)) if self.anwendung => {
                    self.challenge = Some(self.rnd_ic);
                    Ok([&self.rnd_ic[..], &[0x90, 0x00]].concat())
                }
                (Some(0x00), Some(0x82)) if self.anwendung => {
                    let Some(rnd_ic) = self.challenge.take() else { return Ok(vec![0x69, 0x85]) };
                    if a.len() != 46 || a[4] != 0x28 { return Ok(vec![0x67, 0x00]); }
                    let (e_ifd, m_ifd) = (&a[5..37], &a[37..45]);
                    if retail_mac(&self.k_mac, &polster(e_ifd))[..] != m_ifd[..] { return Ok(vec![0x63, 0x00]); }
                    let s = tdes_cbc(&self.k_enc, e_ifd, false);
                    if s[8..16] != rnd_ic { return Ok(vec![0x63, 0x00]); }
                    let (rnd_ifd, k_ifd) = (&s[..8], &s[16..32]);
                    let mut r = rnd_ic.to_vec();
                    r.extend_from_slice(rnd_ifd);
                    r.extend_from_slice(&self.k_ic);
                    let e_ic = tdes_cbc(&self.k_enc, &r, true);
                    let m_ic = retail_mac(&self.k_mac, &polster(&e_ic));
                    let mut seed = [0u8; 16];
                    for i in 0..16 { seed[i] = k_ifd[i] ^ self.k_ic[i]; }
                    let mut ssc = [0u8; 8];
                    ssc[..4].copy_from_slice(&rnd_ic[4..]);
                    ssc[4..].copy_from_slice(&rnd_ifd[4..]);
                    self.sitzung = Some(Sitzung { ks_enc: ableiten(&seed, 1), ks_mac: ableiten(&seed, 2), ssc: u64::from_be_bytes(ssc) });
                    Ok([e_ic, m_ic.to_vec(), vec![0x90, 0x00]].concat())
                }
                _ => Ok(vec![0x69, 0x82]),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::simulation::ChipSim;
    use super::*;

    fn h(s: &str) -> Vec<u8> {
        let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }
    fn a16(s: &str) -> [u8; 16] { h(s).try_into().unwrap() }
    fn a8(s: &str) -> [u8; 8] { h(s).try_into().unwrap() }

    /// ICAO Doc 9303 Teil 11, Anhang D.2: Schlüsselableitung aus der MRZ.
    #[test]
    fn icao_d2_schluesselableitung() {
        let info = mrz_info("L898902C", "690806", "940623");
        assert_eq!(info, "L898902C<369080619406236");
        assert_eq!(Sha1::digest(info.as_bytes())[..], h("239AB9CB282DAF66231DC5A4DF6BFBAEDF477565")[..]);
        assert_eq!(seed(&info), a16("239AB9CB282DAF66231DC5A4DF6BFBAE"));
        let (k_enc, k_mac) = bac_schluessel(&info);
        assert_eq!(k_enc, a16("AB94FDECF2674FDFB9B391F85D7F76F2"));
        assert_eq!(k_mac, a16("7962D9ECE03D1ACD4C76089DCE131543"));
    }

    /// Antwortet nach Drehbuch und prüft dabei die gesendeten APDUs.
    struct Drehbuch { schritte: Vec<(Vec<u8>, Vec<u8>)>, i: usize }
    impl Kartenleser for Drehbuch {
        fn uebertragen(&mut self, a: &[u8]) -> Result<Vec<u8>, String> {
            let (erwartet, antwort) = &self.schritte[self.i];
            if !erwartet.is_empty() { assert_eq!(hexs(a), hexs(erwartet), "APDU {}", self.i); }
            self.i += 1;
            Ok(antwort.clone())
        }
    }
    fn hexs(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02X}")).collect() }

    /// Anhang D.3: Gegenseitige Authentisierung (BAC) und Sitzungsschlüssel.
    #[test]
    fn icao_d3_bac() {
        let (k_enc, k_mac) = bac_schluessel(&mrz_info("L898902C", "690806", "940623"));
        let s = h("781723860C06C2264608F919887022120B795240CB7049B01C19B33E32804F0B");
        let e_ifd = tdes_cbc(&k_enc, &s, true);
        assert_eq!(e_ifd, h("72C29C2371CC9BDB65B779B8E8D37B29ECC154AA56A8799FAE2F498F76ED92F2"));
        assert_eq!(retail_mac(&k_mac, &polster(&e_ifd)), a8("5F1448EEA8AD90A7"));
        let mut d = Drehbuch { i: 0, schritte: vec![
            (h("0084000008"), h("4608F91988702212 9000")),
            (h("0082000028 72C29C2371CC9BDB65B779B8E8D37B29ECC154AA56A8799FAE2F498F76ED92F2 5F1448EEA8AD90A7 28"),
             h("46B9342A41396CD7386BF5803104D7CEDC122B9132139BAF2EEDC94EE178534F 2F2D235D074D7449 9000")),
        ] };
        let sitzung = bac(&mut d, &k_enc, &k_mac, a8("781723860C06C226"), a16("0B795240CB7049B01C19B33E32804F0B")).unwrap();
        assert_eq!(sitzung.ks_enc, a16("979EC13B1CBFE9DCD01AB0FED307EAE5"));
        assert_eq!(sitzung.ks_mac, a16("F1CB1F1FB5ADF208806B89DC579DC1F8"));
        assert_eq!(sitzung.ssc, u64::from_be_bytes(a8("887022120C06C226")));
    }

    /// Anhang D.4: Secure Messaging (SELECT EF.COM, READ BINARY 4 Byte, READ BINARY 18 Byte).
    #[test]
    fn icao_d4_secure_messaging() {
        let mut s = Sitzung { ks_enc: a16("979EC13B1CBFE9DCD01AB0FED307EAE5"), ks_mac: a16("F1CB1F1FB5ADF208806B89DC579DC1F8"), ssc: u64::from_be_bytes(a8("887022120C06C226")) };
        let a = s.schuetzen(0x00, 0xA4, 0x02, 0x0C, &[0x01, 0x1E], None);
        assert_eq!(hexs(&a), hexs(&h("0CA4020C158709016375432908C044F68E08BF8B92D635FF24F800")));
        let (d, sw) = s.entpacken(&h("990290008E08FA855A5D4C50A8ED9000")).unwrap();
        assert!(d.is_empty() && sw == 0x9000);
        let a = s.schuetzen(0x00, 0xB0, 0x00, 0x00, &[], Some(4));
        assert_eq!(hexs(&a), hexs(&h("0CB000000D9701048E08ED6705417E96BA5500")));
        let (d, sw) = s.entpacken(&h("8709019FF0EC34F9922651990290008E08AD55CC17140B2DED9000")).unwrap();
        assert_eq!((hexs(&d), sw), ("60145F01".to_string(), 0x9000));
        let a = s.schuetzen(0x00, 0xB0, 0x00, 0x04, &[], Some(0x12));
        assert_eq!(hexs(&a), hexs(&h("0CB000040D9701128E082EA28A70F3C7B53500")));
        let (d, _) = s.entpacken(&h("871901FB9235F4E4037F2327DCC8964F1F9B8C30F42C8E2FFF224A990290008E08C8B2787EAEA07D749000")).unwrap();
        assert_eq!(hexs(&d), "04303130365F36063034303030305C026175");
        // dieselbe Antwort ein zweites Mal (SSC weiter) wird abgewiesen
        assert_eq!(s.entpacken(&h("871901FB9235F4E4037F2327DCC8964F1F9B8C30F42C8E2FFF224A990290008E08C8B2787EAEA07D749000")).unwrap_err(), ChipFehler::Sicherung);
    }

    #[test]
    fn datum_und_pruefziffer() {
        assert_eq!(jjmmtt("12.08.1964").as_deref(), Some("640812"));
        assert_eq!(jjmmtt("1.2.2031").as_deref(), Some("310201"));
        assert_eq!(jjmmtt("12081964").as_deref(), Some("640812"));
        assert_eq!(jjmmtt("640812").as_deref(), Some("640812"));
        assert_eq!(jjmmtt(""), None);
        // BSI-Muster Reisepass: C01X00T47, Prüfziffer 8
        assert_eq!(mrz_info("C01X00T47", "640812", "270228"), "C01X00T47864081252702283");
    }

    fn muster_jpeg() -> Vec<u8> {
        let mut bild = image::GrayImage::new(60, 80);
        for (x, y, p) in bild.enumerate_pixels_mut() { p.0 = [((x * 3 + y * 2) % 256) as u8]; }
        let mut v = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageLuma8(bild).write_to(&mut v, image::ImageFormat::Jpeg).unwrap();
        v.into_inner()
    }

    const MUSTER: [&str; 2] = ["P<D<<MUSTERMANN<<ERIKA<<<<<<<<<<<<<<<<<<<<<<", "C01X00T478D<<6408125F2702283<<<<<<<<<<<<<<<4"];

    /// Ganzer Ablauf gegen den simulierten Chip: Anwendung, BAC, DG1, DG2 (JPEG).
    #[test]
    fn simulation_musterpass_jpeg() {
        let jpeg = muster_jpeg();
        let mut chip = ChipSim::neu("C01X00T47", "640812", "270228", ChipSim::musterpass(&MUSTER, &jpeg));
        let d = lies_pass(&mut chip, "C01X00T47", "640812", "270228").unwrap();
        assert_eq!(d.mrz, MUSTER.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        let f = d.foto.expect("Foto");
        assert_eq!(f.art, BildArt::Jpeg);
        assert_eq!(f.daten, jpeg);
        assert!(image::load_from_memory(&f.daten).is_ok());
        assert!(chip.apdus > 6, "{} APDUs", chip.apdus);
    }

    /// Großes DG2 (mehrere READ BINARY mit 0xDF Byte) und JPEG 2000: Bild wird erkannt, aber als JPEG 2000 gemeldet.
    #[test]
    fn simulation_jpeg2000_und_lange_datei() {
        let mut jp2 = h("0000000C6A5020200D0A870A");
        jp2.extend((0..9000u32).map(|i| (i * 7 % 251) as u8));
        let mut chip = ChipSim::neu("C01X00T47", "640812", "270228", ChipSim::musterpass(&MUSTER, &jp2));
        let d = lies_pass(&mut chip, "C01X00T47", "640812", "270228").unwrap();
        let f = d.foto.unwrap();
        assert_eq!(f.art, BildArt::Jpeg2000);
        assert_eq!(f.daten, jp2);
        assert!(chip.apdus > 40);
    }

    #[test]
    fn simulation_td1_und_fehler() {
        // falsches Geburtsdatum: Chip lehnt BAC ab
        let mut chip = ChipSim::neu("C01X00T47", "640812", "270228", ChipSim::musterpass(&MUSTER, &muster_jpeg()));
        assert_eq!(lies_pass(&mut chip, "C01X00T47", "640813", "270228").unwrap_err(), ChipFehler::Zugang);
        // verfälschte MAC in der Antwort
        let mut chip = ChipSim::neu("C01X00T47", "640812", "270228", ChipSim::musterpass(&MUSTER, &muster_jpeg()));
        chip.mac_verfaelschen = true;
        assert_eq!(lies_pass(&mut chip, "C01X00T47", "640812", "270228").unwrap_err(), ChipFehler::Sicherung);
        // Pass zu früh weggenommen
        let mut chip = ChipSim::neu("C01X00T47", "640812", "270228", ChipSim::musterpass(&MUSTER, &muster_jpeg()));
        chip.abbruch_nach = Some(5);
        assert!(matches!(lies_pass(&mut chip, "C01X00T47", "640812", "270228").unwrap_err(), ChipFehler::Verbindung(_)));
        // kein Reisepass (andere Anwendung)
        struct Leer;
        impl Kartenleser for Leer { fn uebertragen(&mut self, _: &[u8]) -> Result<Vec<u8>, String> { Ok(vec![0x6A, 0x82]) } }
        assert_eq!(lies_pass(&mut Leer, "C01X00T47", "640812", "270228").unwrap_err(), ChipFehler::KeinPass);
        // TD1 (3 × 30) in DG1, ohne DG2
        let td1 = ["I<UTOD231458907<<<<<<<<<<<<<<<", "7408122F1204159UTO<<<<<<<<<<<6", "ERIKSSON<<ANNA<MARIA<<<<<<<<<<"];
        let mut dateien = ChipSim::musterpass(&td1, &muster_jpeg());
        dateien.retain(|(f, _)| f != &[0x01, 0x02]);
        let mut chip = ChipSim::neu("D23145890", "740812", "120415", dateien);
        let d = lies_pass(&mut chip, "D23145890", "740812", "120415").unwrap();
        assert_eq!(d.mrz.len(), 3);
        assert!(d.foto.is_none() && d.foto_fehler.is_some());
    }

    #[test]
    fn tlv_lesen() {
        assert_eq!(tlv_kopf(&[0x5F, 0x1F, 0x81, 0x90]), Some((0x5F1F, 4, 0x90)));
        assert_eq!(tlv_kopf(&[0x75, 0x82, 0x3A, 0x10]), Some((0x75, 4, 0x3A10)));
        let t = tlv(0x7F61, &[1, 2, 3]);
        assert_eq!(t, vec![0x7F, 0x61, 3, 1, 2, 3]);
        assert_eq!(tlv_pfad(&tlv(0x75, &t), &[0x75, 0x7F61]), Some(&[1u8, 2, 3][..]));
    }
}
