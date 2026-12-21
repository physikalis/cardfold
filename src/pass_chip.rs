//! Chip elektronischer Reisepässe (eMRTD) lesen, nach ICAO Doc 9303 Teil 10 (Dateien) und Teil 11 (Zugang),
//! jeweils mit dem Schlüssel aus der MRZ (Passnummer, Geburtsdatum, Ablaufdatum):
//! - PACE (Teil 11, 4.4), wenn EF.CardAccess es anbietet: ECDH mit Generic Mapping auf brainpoolP256r1,
//!   NIST P-256 oder P-384, danach Secure Messaging mit AES (CBC) und CMAC. Pässe, die nur PACE kennen
//!   (z. B. neuere Dienstpässe), lehnen BAC mit 6A88 ab.
//! - sonst Basic Access Control (BAC), danach Secure Messaging mit 3DES (2 Schlüssel, CBC) und Retail-MAC
//!   (ISO/IEC 9797-1, Algorithmus 3).
//! Gelesen werden DG1 (MRZ) und DG2 (Gesichtsbild, JPEG oder JPEG 2000).
//!
//! Plattformneutral und ohne Gerätezugriff: Die Gegenstelle ist ein [`Kartenleser`], der nur APDUs
//! überträgt (Android: `IsoDep.transceive` über JNI; Tests: die Chip-Simulation unten).
//!
//! Nicht umgesetzt: PACE mit DH-Gruppen, Integrated/Chip Authentication Mapping und eigenen Bereichsparametern
//! (dann BAC), Passive Authentication (Signaturprüfung von EF.SOD) und Chip-/Active Authentication.
//! Beim deutschen Personalausweis und beim eAT gibt der Chip ohne Berechtigungszertifikat nichts heraus;
//! andere Ausweiskarten (z. B. mit CAN über PACE) liefern DG1/DG2 wie Pässe.

use des::cipher::generic_array::GenericArray;
use des::cipher::{BlockDecrypt, BlockEncrypt, KeyInit};
use des::{Des, TdesEde2};
use num_bigint::BigUint;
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
            ChipFehler::Zugang => write!(f, "Zugang abgelehnt"),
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
pub fn polster(d: &[u8]) -> Vec<u8> { polster_auf(d, 8) }

/// Wie [`polster`], bis zum Vielfachen der Blockgröße (8 bei 3DES, 16 bei AES).
pub fn polster_auf(d: &[u8], block: usize) -> Vec<u8> {
    let mut v = d.to_vec();
    v.push(0x80);
    while v.len() % block != 0 { v.push(0); }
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

/// Ein AES-Block (Schlüssel 16, 24 oder 32 Byte).
pub fn aes_block(k: &[u8], b: &[u8], verschluesseln: bool) -> [u8; 16] {
    let mut g = GenericArray::clone_from_slice(b);
    macro_rules! los { ($t:ty) => {{ let c = <$t>::new_from_slice(k).expect("Schlüssellänge"); if verschluesseln { c.encrypt_block(&mut g) } else { c.decrypt_block(&mut g) } }} }
    match k.len() { 16 => los!(aes::Aes128), 24 => los!(aes::Aes192), _ => los!(aes::Aes256) }
    let mut o = [0u8; 16];
    o.copy_from_slice(&g);
    o
}

/// AES im CBC-Modus mit gegebenem IV; Länge muss ein Vielfaches von 16 sein.
pub fn aes_cbc(k: &[u8], iv: &[u8; 16], daten: &[u8], verschluesseln: bool) -> Vec<u8> {
    let mut iv = *iv;
    let mut aus = Vec::with_capacity(daten.len());
    for blk in daten.chunks(16) {
        let mut b = [0u8; 16];
        b[..blk.len()].copy_from_slice(blk);
        if verschluesseln {
            for i in 0..16 { b[i] ^= iv[i]; }
            iv = aes_block(k, &b, true);
            aus.extend_from_slice(&iv);
        } else {
            let mut d = aes_block(k, &b, false);
            for i in 0..16 { d[i] ^= iv[i]; }
            iv = b;
            aus.extend_from_slice(&d);
        }
    }
    aus
}

/// AES-CMAC (NIST SP 800-38B, RFC 4493).
pub fn cmac(k: &[u8], m: &[u8]) -> [u8; 16] {
    let doppeln = |b: [u8; 16]| {
        let mut o = [0u8; 16];
        let mut uebertrag = 0;
        for i in (0..16).rev() { o[i] = (b[i] << 1) | uebertrag; uebertrag = b[i] >> 7; }
        if b[0] & 0x80 != 0 { o[15] ^= 0x87; }
        o
    };
    let k1 = doppeln(aes_block(k, &[0u8; 16], true));
    let k2 = doppeln(k1);
    let n = m.len().div_ceil(16).max(1);
    let rest = &m[(n - 1) * 16..];
    let mut letzter = [0u8; 16];
    letzter[..rest.len()].copy_from_slice(rest);
    let unter = if !m.is_empty() && rest.len() == 16 { k1 } else { letzter[rest.len()] = 0x80; k2 };
    for i in 0..16 { letzter[i] ^= unter[i]; }
    let mut x = [0u8; 16];
    for blk in m.chunks(16).take(n - 1) {
        for i in 0..16 { x[i] ^= blk[i]; }
        x = aes_block(k, &x, true);
    }
    for i in 0..16 { x[i] ^= letzter[i]; }
    aes_block(k, &x, true)
}

/// Schlüsselableitung für PACE und AES-Sitzungen (Teil 11, 9.7.1): SHA-1 bei 16 Byte, sonst SHA-256, gekürzt.
pub fn kdf(k: &[u8], c: u32, laenge: usize) -> Vec<u8> {
    if laenge <= 16 {
        let mut h = Sha1::new();
        h.update(k);
        h.update(c.to_be_bytes());
        h.finalize()[..laenge].to_vec()
    } else {
        let mut h = sha2::Sha256::new();
        h.update(k);
        h.update(c.to_be_bytes());
        h.finalize()[..laenge].to_vec()
    }
}

fn k16(k: &[u8]) -> [u8; 16] {
    let mut o = [0u8; 16];
    o.copy_from_slice(&k[..16]);
    o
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

/// Gesicherte Sitzung: nach BAC 3DES mit Retail-MAC und 8-Byte-SSC, nach PACE AES mit CMAC und 16-Byte-SSC.
#[derive(Clone, Debug)]
pub struct Sitzung {
    pub ks_enc: Vec<u8>,
    pub ks_mac: Vec<u8>,
    /// Sendefolgezähler (SSC)
    pub ssc: u128,
    pub aes: bool,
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
    Ok(Sitzung { ks_enc: ableiten(&seed, 1).to_vec(), ks_mac: ableiten(&seed, 2).to_vec(), ssc: u64::from_be_bytes(ssc) as u128, aes: false })
}

impl Sitzung {
    fn block(&self) -> usize { if self.aes { 16 } else { 8 } }

    /// Auffüllen auf die Blockgröße der Sitzung.
    pub fn polstern(&self, d: &[u8]) -> Vec<u8> { polster_auf(d, self.block()) }

    /// MAC über SSC ‖ Daten (aufgefüllt): Retail-MAC bzw. CMAC, jeweils 8 Byte.
    pub fn mac(&self, daten: &[u8]) -> Vec<u8> {
        let mut n = if self.aes { self.ssc.to_be_bytes().to_vec() } else { (self.ssc as u64).to_be_bytes().to_vec() };
        n.extend_from_slice(daten);
        let n = self.polstern(&n);
        if self.aes { cmac(&self.ks_mac, &n)[..8].to_vec() } else { retail_mac(&k16(&self.ks_mac), &n).to_vec() }
    }

    /// Ver- bzw. entschlüsseln (aufgefüllte Daten): 3DES-CBC mit Null-IV bzw. AES-CBC mit IV = E(KS_enc, SSC).
    pub fn chiffre(&self, daten: &[u8], verschluesseln: bool) -> Vec<u8> {
        if self.aes {
            let iv = aes_block(&self.ks_enc, &self.ssc.to_be_bytes(), true);
            aes_cbc(&self.ks_enc, &iv, daten, verschluesseln)
        } else {
            tdes_cbc(&k16(&self.ks_enc), daten, verschluesseln)
        }
    }

    /// Befehl schützen (Teil 11, 9.8.6): Kopf maskiert, Daten in DO'87', Le in DO'97', MAC in DO'8E'.
    pub fn schuetzen(&mut self, cla: u8, ins: u8, p1: u8, p2: u8, daten: &[u8], le: Option<u8>) -> Vec<u8> {
        let cla = cla | 0x0C;
        // SSC zuerst erhöhen: bei AES hängt der IV davon ab
        self.ssc = self.ssc.wrapping_add(1);
        let kopf = self.polstern(&[cla, ins, p1, p2]);
        let mut do87 = vec![];
        if !daten.is_empty() {
            let mut w = vec![0x01];
            w.extend(self.chiffre(&self.polstern(daten), true));
            do87 = tlv(0x87, &w);
        }
        let do97 = le.map(|le| vec![0x97, 0x01, le]).unwrap_or_default();
        let mut n = kopf;
        n.extend(&do87);
        n.extend(&do97);
        let cc = self.mac(&n);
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
        let mut mac_daten = vec![];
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
        if self.mac(&mac_daten)[..] != cc[..] { return Err(ChipFehler::Sicherung); }
        let daten = match do87 {
            Some(w) if w.first() == Some(&0x01) && (w.len() - 1) % self.block() == 0 => entpolster(&self.chiffre(&w[1..], false))?,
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

// ---- PACE (Teil 11, 4.4): ECDH mit Generic Mapping, AES ------------------------------------------

/// Elliptische Kurve y² = x³ + ax + b über GF(p) mit Basispunkt G der Ordnung n (affine Koordinaten).
#[derive(Clone, Debug)]
pub struct Kurve { p: BigUint, a: BigUint, b: BigUint, g: (BigUint, BigUint), pub n: BigUint, pub laenge: usize }

/// Punkt der Kurve; `None` ist der unendlich ferne Punkt.
pub type Punkt = Option<(BigUint, BigUint)>;

fn zahl(h: &str) -> BigUint { BigUint::parse_bytes(h.as_bytes(), 16).expect("Hex-Konstante") }

/// Standardisierte Bereichsparameter (Teil 11, 9.5.1; Kennung = PACEInfo.parameterId).
pub fn kurve(id: u8) -> Option<Kurve> {
    let (p, a, b, gx, gy, n) = match id {
        // NIST P-256 (secp256r1)
        12 => ("FFFFFFFF00000001000000000000000000000000FFFFFFFFFFFFFFFFFFFFFFFF", "",
               "5AC635D8AA3A93E7B3EBBD55769886BC651D06B0CC53B0F63BCE3C3E27D2604B",
               "6B17D1F2E12C4247F8BCE6E563A440F277037D812DEB33A0F4A13945D898C296",
               "4FE342E2FE1A7F9B8EE7EB4A7C0F9E162BCE33576B315ECECBB6406837BF51F5",
               "FFFFFFFF00000000FFFFFFFFFFFFFFFFBCE6FAADA7179E84F3B9CAC2FC632551"),
        // brainpoolP256r1 (RFC 5639), in deutschen Pässen üblich
        13 => ("A9FB57DBA1EEA9BC3E660A909D838D726E3BF623D52620282013481D1F6E5377",
               "7D5A0975FC2C3057EEF67530417AFFE7FB8055C126DC5C6CE94A4B44F330B5D9",
               "26DC5C6CE94A4B44F330B5D9BBD77CBF958416295CF7E1CE6BCCDC18FF8C07B6",
               "8BD2AEB9CB7E57CB2C4B482FFC81B7AFB9DE27E1E3BD23C23A4453BD9ACE3262",
               "547EF835C3DAC4FD97F8461A14611DC9C27745132DED8E545C1D54C72F046997",
               "A9FB57DBA1EEA9BC3E660A909D838D718C397AA3B561A6F7901E0E82974856A7"),
        // NIST P-384 (secp384r1)
        15 => ("FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFEFFFFFFFF0000000000000000FFFFFFFF", "",
               "B3312FA7E23EE7E4988E056BE3F82D19181D9C6EFE8141120314088F5013875AC656398D8A2ED19D2A85C8EDD3EC2AEF",
               "AA87CA22BE8B05378EB1C71EF320AD746E1D3B628BA79B9859F741E082542A385502F25DBF55296C3A545E3872760AB7",
               "3617DE4A96262C6F5D9E98BF9292DC29F8F41DBD289A147CE9DA3113B5F0B8C00A60B1CE1D7E819D7A431D7C90EA0E5F",
               "FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFC7634D81F4372DDF581A0DB248B0A77AECEC196ACCC52973"),
        _ => return None,
    };
    let p = zahl(p);
    let laenge = p.bits().div_ceil(8) as usize;
    let a = if a.is_empty() { &p - 3u32 } else { zahl(a) };
    Some(Kurve { a, b: zahl(b), g: (zahl(gx), zahl(gy)), n: zahl(n), laenge, p })
}

impl Kurve {
    fn minus(&self, x: &BigUint, y: &BigUint) -> BigUint { ((x % &self.p) + &self.p - (y % &self.p)) % &self.p }
    fn kehrwert(&self, x: &BigUint) -> BigUint { x.modinv(&self.p).unwrap_or_default() }

    pub fn auf_kurve(&self, (x, y): &(BigUint, BigUint)) -> bool {
        x < &self.p && y < &self.p && (y * y) % &self.p == (x * x * x + &self.a * x + &self.b) % &self.p
    }

    pub fn addieren(&self, p1: &Punkt, p2: &Punkt) -> Punkt {
        let (Some((x1, y1)), Some((x2, y2))) = (p1, p2) else { return p1.clone().or_else(|| p2.clone()) };
        let l = if x1 == x2 {
            if (y1 + y2) % &self.p == BigUint::ZERO { return None; }
            ((3u32 * x1 * x1 + &self.a) % &self.p) * self.kehrwert(&((2u32 * y1) % &self.p)) % &self.p
        } else {
            self.minus(y2, y1) * self.kehrwert(&self.minus(x2, x1)) % &self.p
        };
        let x3 = self.minus(&self.minus(&(&l * &l), x1), x2);
        let y3 = self.minus(&(&l * self.minus(x1, &x3)), y1);
        Some((x3, y3))
    }

    /// k · P (Verdoppeln und Addieren).
    pub fn mal(&self, k: &BigUint, pkt: &Punkt) -> Punkt {
        let mut r: Punkt = None;
        for i in (0..k.bits()).rev() {
            r = self.addieren(&r, &r);
            if k.bit(i) { r = self.addieren(&r, pkt); }
        }
        r
    }

    pub fn basis(&self) -> Punkt { Some(self.g.clone()) }

    /// Feldelement mit fester Länge (big endian).
    pub fn fest(&self, z: &BigUint) -> Vec<u8> {
        let b = z.to_bytes_be();
        let mut v = vec![0u8; self.laenge.saturating_sub(b.len())];
        v.extend(b);
        v
    }

    /// Punkt unkomprimiert: 04 ‖ x ‖ y.
    pub fn kodieren(&self, pkt: &Punkt) -> Vec<u8> {
        match pkt { Some((x, y)) => [vec![0x04], self.fest(x), self.fest(y)].concat(), None => vec![0x00] }
    }

    /// Punkt aus 04 ‖ x ‖ y, nur wenn er auf der Kurve liegt.
    pub fn dekodieren(&self, d: &[u8]) -> Punkt {
        if d.len() != 1 + 2 * self.laenge || d[0] != 0x04 { return None; }
        let q = (BigUint::from_bytes_be(&d[1..1 + self.laenge]), BigUint::from_bytes_be(&d[1 + self.laenge..]));
        self.auf_kurve(&q).then_some(q)
    }

    /// Zufälliger geheimer Schlüssel in [1, n − 1].
    pub fn zufall(&self) -> Result<BigUint, ChipFehler> {
        let mut z = vec![0u8; self.laenge + 8];
        getrandom::fill(&mut z).map_err(|e| ChipFehler::Verbindung(e.to_string()))?;
        Ok(BigUint::from_bytes_be(&z) % (&self.n - 1u32) + 1u32)
    }
}

/// OID-Anfang id-PACE-ECDH-GM (0.4.0.127.0.7.2.2.4.2), danach 2/3/4 = AES-128/192/256.
const PACE_ECDH_GM: [u8; 9] = [0x04, 0x00, 0x7F, 0x00, 0x07, 0x02, 0x02, 0x04, 0x02];

/// PACE-Verfahren aus EF.CardAccess (SET OF SecurityInfo): (OID, Bereichsparameter), wenn unterstützt.
pub fn pace_wahl(card_access: &[u8]) -> Option<(Vec<u8>, u8)> {
    let menge = tlv_pfad(card_access, &[0x31])?;
    let mut wahl = None;
    for (tag, wert, _) in tlv_liste(menge) {
        if tag != 0x30 { continue; }
        let teile = tlv_liste(wert);
        let Some(&(0x06, oid, _)) = teile.first() else { continue };
        let param = teile.iter().skip(2).find(|(t, _, _)| *t == 0x02).and_then(|(_, w, _)| w.last().copied());
        if oid.len() == 10 && oid[..9] == PACE_ECDH_GM && (2..=4).contains(&oid[9]) {
            if let Some(p) = param.filter(|p| kurve(*p).is_some()) { wahl = Some((oid.to_vec(), p)); }
        } else if oid.len() == 10 && oid[..8] == PACE_ECDH_GM[..8] {
            notiz(format!("PACE-Verfahren {}.{} Parameter {} nicht unterstützt", oid[8], oid[9], param.unwrap_or(0)));
        }
    }
    wahl
}

/// EF.CardAccess (011C) ungesichert lesen; `None`, wenn es fehlt.
fn card_access_lesen(l: &mut dyn Kartenleser) -> Result<Option<Vec<u8>>, ChipFehler> {
    let r = senden(l, &[0x00, 0xA4, 0x02, 0x0C, 0x02, 0x01, 0x1C])?;
    if sw_von(&r) != 0x9000 { notiz(format!("kein EF.CardAccess (SW {:04X})", sw_von(&r))); return Ok(None); }
    let mut d: Vec<u8> = vec![];
    loop {
        let off = d.len();
        let mut r = senden(l, &[0x00, 0xB0, (off >> 8) as u8, off as u8, 0x00])?;
        if sw_von(&r) & 0xFF00 == 0x6C00 { r = senden(l, &[0x00, 0xB0, (off >> 8) as u8, off as u8, r[r.len() - 1]])?; }
        let sw = sw_von(&r);
        if (sw != 0x9000 && sw != 0x6282) || r.len() <= 2 { break; }
        d.extend_from_slice(&r[..r.len() - 2]);
        match tlv_kopf(&d) { Some((_, k, w)) if d.len() < k + w && off < 0x1000 => continue, _ => break }
    }
    if d.is_empty() { notiz("EF.CardAccess leer".into()); return Ok(None); }
    notiz("EF.CardAccess vorhanden".into());
    Ok(Some(d))
}

/// GENERAL AUTHENTICATE mit Daten im Container '7C'; liefert den Inhalt des Antwort-Containers.
fn general_authenticate(l: &mut dyn Kartenleser, daten: &[u8], letzter: bool, schritt: &str) -> Result<Vec<u8>, ChipFehler> {
    let t = tlv(0x7C, daten);
    let mut a = vec![if letzter { 0x00 } else { 0x10 }, 0x86, 0x00, 0x00, t.len() as u8];
    a.extend(t);
    a.push(0x00);
    let r = senden(l, &a)?;
    if sw_von(&r) != 0x9000 { notiz(format!("PACE {schritt}: SW {:04X}", sw_von(&r))); return Err(ChipFehler::Zugang); }
    match tlv_pfad(&r[..r.len() - 2], &[0x7C]) {
        Some(w) => Ok(w.to_vec()),
        None => { notiz(format!("PACE {schritt}: Antwort ohne 7C")); Err(ChipFehler::Zugang) }
    }
}

/// Passwort für PACE (Teil 11, 4.4.1 und 9.7.3): MRZ-Information (K = SHA-1(MRZ-Information), Referenz 1)
/// oder Zugangsnummer CAN von der Kartenvorderseite (K = CAN als Zeichenfolge, Referenz 2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Passwort { Mrz(String), Can(String) }

impl Passwort {
    fn schluessel(&self) -> Vec<u8> {
        match self { Passwort::Mrz(info) => Sha1::digest(info.as_bytes()).to_vec(), Passwort::Can(can) => can.as_bytes().to_vec() }
    }
    fn referenz(&self) -> u8 { match self { Passwort::Mrz(_) => 0x01, Passwort::Can(_) => 0x02 } }
}

/// PACE mit zufälligen Schlüsseln.
pub fn pace(l: &mut dyn Kartenleser, pw: &Passwort, oid: &[u8], param: u8) -> Result<Sitzung, ChipFehler> {
    let k = kurve(param).ok_or(ChipFehler::Zugang)?;
    let (sk_map, sk_e) = (k.zufall()?, k.zufall()?);
    pace_mit(l, pw, oid, param, &sk_map, &sk_e)
}

/// PACE nach Teil 11, 4.4.3 mit vorgegebenen geheimen Schlüsseln (für Tests):
/// MSE:Set AT, verschlüsselte Zufallszahl s, Generic Mapping G̃ = s·G + H, Schlüsselaustausch auf G̃,
/// Sitzungsschlüssel aus der x-Koordinate, gegenseitige Prüfung der Authentisierungsmarken.
pub fn pace_mit(l: &mut dyn Kartenleser, pw: &Passwort, oid: &[u8], param: u8, sk_map: &BigUint, sk_e: &BigUint) -> Result<Sitzung, ChipFehler> {
    let kv = kurve(param).ok_or(ChipFehler::Zugang)?;
    let laenge = match oid.get(9) { Some(2) => 16, Some(3) => 24, _ => 32 };
    // MSE:Set AT – Verfahren, Passwort (MRZ = 1, CAN = 2), Bereichsparameter
    let d = [tlv(0x80, oid), tlv(0x83, &[pw.referenz()]), tlv(0x84, &[param])].concat();
    let mut a = vec![0x00, 0x22, 0xC1, 0xA4, d.len() as u8];
    a.extend(d);
    let r = senden(l, &a)?;
    if sw_von(&r) != 0x9000 && sw_von(&r) & 0xFFF0 != 0x63C0 { notiz(format!("PACE MSE: SW {:04X}", sw_von(&r))); return Err(ChipFehler::Zugang); }
    // 1. verschlüsselte Zufallszahl, entschlüsselt mit K_π = KDF(K, 3), K aus MRZ-Information bzw. CAN
    let k_pi = kdf(&pw.schluessel(), 3, laenge);
    let r = general_authenticate(l, &[], false, "Zufallszahl")?;
    let z = tlv_pfad(&r, &[0x80]).filter(|z| !z.is_empty() && z.len() % 16 == 0).ok_or(ChipFehler::Zugang)?;
    let s = BigUint::from_bytes_be(&aes_cbc(&k_pi, &[0u8; 16], z, false));
    // 2. Generic Mapping
    let g = kv.basis();
    let pk_map = kv.mal(sk_map, &g);
    let r = general_authenticate(l, &tlv(0x81, &kv.kodieren(&pk_map)), false, "Abbildung")?;
    let pk_chip_map = kv.dekodieren(tlv_pfad(&r, &[0x82]).unwrap_or_default());
    if pk_chip_map.is_none() { notiz("PACE Abbildung: Punkt ungültig".into()); return Err(ChipFehler::Zugang); }
    let h = kv.mal(sk_map, &pk_chip_map);
    let g_neu = kv.addieren(&kv.mal(&s, &g), &h);
    if g_neu.is_none() { return Err(ChipFehler::Zugang); }
    // 3. Schlüsselaustausch auf G̃
    let pk_e = kv.mal(sk_e, &g_neu);
    let r = general_authenticate(l, &tlv(0x83, &kv.kodieren(&pk_e)), false, "Schlüsselaustausch")?;
    let pk_chip_e = kv.dekodieren(tlv_pfad(&r, &[0x84]).unwrap_or_default());
    if pk_chip_e.is_none() || pk_chip_e == pk_e { notiz("PACE Schlüsselaustausch: Punkt ungültig".into()); return Err(ChipFehler::Zugang); }
    let (kx, _) = kv.mal(sk_e, &pk_chip_e).ok_or(ChipFehler::Zugang)?;
    let geteilt = kv.fest(&kx);
    let (ks_enc, ks_mac) = (kdf(&geteilt, 1, laenge), kdf(&geteilt, 2, laenge));
    // 4. Authentisierungsmarken: CMAC über den öffentlichen Schlüssel der Gegenseite
    let marke = |pk: &Punkt| cmac(&ks_mac, &tlv(0x7F49, &[tlv(0x06, oid), tlv(0x86, &kv.kodieren(pk))].concat()))[..8].to_vec();
    let r = general_authenticate(l, &tlv(0x85, &marke(&pk_chip_e)), true, "Marke")?;
    if tlv_pfad(&r, &[0x86]) != Some(&marke(&pk_e)[..]) { notiz("PACE: Marke des Chips falsch".into()); return Err(ChipFehler::Sicherung); }
    notiz(format!("PACE erfolgreich (AES-{}, Parameter {param})", laenge * 8));
    Ok(Sitzung { ks_enc, ks_mac, ssc: 0, aes: true })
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
    let info = mrz_info(nummer, geburt, ablauf);
    const AID: [u8; 7] = [0xA0, 0x00, 0x00, 0x02, 0x47, 0x10, 0x01];
    // Erst PACE, wenn EF.CardAccess es anbietet; scheitert es (nicht an der Verbindung), dann BAC
    let mut gesichert = None;
    if let Some(ca) = card_access_lesen(l)? {
        if let Some((oid, param)) = pace_wahl(&ca) {
            match pace(l, &Passwort::Mrz(info.clone()), &oid, param) {
                Ok(s) => gesichert = Some(s),
                Err(e @ ChipFehler::Verbindung(_)) => return Err(e),
                Err(_) => notiz("weiter mit BAC".into()),
            }
        }
    }
    let mut s = match gesichert {
        // eMRTD-Anwendung nach PACE gesichert wählen
        Some(mut s) => {
            let (_, sw) = s.befehl(l, 0xA4, 0x04, 0x0C, &AID, None)?;
            if sw != 0x9000 { notiz(format!("Anwendung nach PACE: SW {sw:04X}")); return Err(ChipFehler::KeinPass); }
            s
        }
        None => {
            let r = senden(l, &[[0x00, 0xA4, 0x04, 0x0C, 0x07].as_slice(), &AID].concat())?;
            if sw_von(&r) != 0x9000 { return Err(ChipFehler::KeinPass); }
            let (k_enc, k_mac) = bac_schluessel(&info);
            bac(l, &k_enc, &k_mac, rnd_ifd, k_ifd)?
        }
    };
    datengruppen(&mut s, l)
}

/// DG1 und DG2 über die gesicherte Sitzung lesen; ein fehlendes oder unlesbares DG2 ist kein Fehler.
fn datengruppen(s: &mut Sitzung, l: &mut dyn Kartenleser) -> Result<ChipDaten, ChipFehler> {
    let mrz = dg1_mrz(&s.lies_datei(l, [0x01, 0x01])?)?;
    let (foto, foto_fehler) = match s.lies_datei(l, [0x01, 0x02]) {
        Ok(dg2) => match dg2_bild(&dg2) { Some(b) => (Some(b), None), None => (None, Some("DG2 ohne Bild".to_string())) },
        Err(e @ ChipFehler::Verbindung(_)) => return Err(e),
        Err(e) => (None, Some(e.to_string())),
    };
    Ok(ChipDaten { mrz, foto, foto_fehler })
}

/// Ganzer Ablauf mit der Zugangsnummer (CAN, sechs Ziffern auf der Vorderseite von Ausweiskarten): nur PACE,
/// denn BAC kennt keine CAN. Ohne PACE-Angebot in EF.CardAccess lehnt Cardfold ab (`Zugang`).
pub fn lies_mit_can(l: &mut dyn Kartenleser, can: &str) -> Result<ChipDaten, ChipFehler> {
    if let Ok(mut d) = DIAGNOSE.lock() { d.clear(); }
    const AID: [u8; 7] = [0xA0, 0x00, 0x00, 0x02, 0x47, 0x10, 0x01];
    let ca = card_access_lesen(l)?.ok_or(ChipFehler::Zugang)?;
    let (oid, param) = pace_wahl(&ca).ok_or(ChipFehler::Zugang)?;
    let mut s = pace(l, &Passwort::Can(can.trim().to_string()), &oid, param)?;
    let (_, sw) = s.befehl(l, 0xA4, 0x04, 0x0C, &AID, None)?;
    if sw != 0x9000 { notiz(format!("Anwendung nach PACE (CAN): SW {sw:04X}")); return Err(ChipFehler::KeinPass); }
    datengruppen(&mut s, l)
}

/// Zugangsdaten als Zeichenfolge, wie sie zwischen Oberfläche, Kotlin und Netz wandern:
/// „Nummer|JJMMTT|JJMMTT“ (MRZ) oder „CAN|123456“.
pub fn lies_zugang(l: &mut dyn Kartenleser, zugang: &str) -> Result<ChipDaten, ChipFehler> {
    let teile: Vec<&str> = zugang.split('|').collect();
    match teile.as_slice() {
        ["CAN", can] if can.len() == 6 && can.bytes().all(|b| b.is_ascii_digit()) => lies_mit_can(l, can),
        [nummer, geburt, ablauf] if !nummer.is_empty() && geburt.len() == 6 && ablauf.len() == 6 => lies_pass(l, nummer, geburt, ablauf),
        _ => Err(ChipFehler::Zugang),
    }
}

/// Zugangsdaten aus den Editorfeldern, normalisiert: [Dokumentnummer (Großbuchstaben, ohne Trennzeichen),
/// Geburtsdatum JJMMTT, Ablaufdatum JJMMTT, CAN (sechs Ziffern)]; leer, was fehlt oder nicht passt.
pub fn zugangsfelder(get: &dyn Fn(&str) -> Option<String>) -> [String; 4] {
    let nummer: String = get("Document Number").unwrap_or_default().trim().to_uppercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    let datum = |k: &str| get(k).and_then(|d| jjmmtt(&d)).filter(|d| d.len() == 6).unwrap_or_default();
    let can: String = get("CAN").unwrap_or_default().chars().filter(|c| c.is_ascii_digit()).collect();
    [nummer, datum("Date of Birth"), datum("Expiry Date"), if can.len() == 6 { can } else { String::new() }]
}

/// Zugangsdaten als Zeichenfolge für [`lies_zugang`]: MRZ-Angaben, wenn alle drei da sind, sonst die CAN.
pub fn zugang_text(f: &[String; 4]) -> Option<String> {
    if !f[0].is_empty() && !f[1].is_empty() && !f[2].is_empty() { Some(format!("{}|{}|{}", f[0], f[1], f[2])) }
    else if !f[3].is_empty() { Some(format!("CAN|{}", f[3])) }
    else { None }
}

/// „Chip lesen“ bei Reisepässen (auch Dienst- und Diplomatenpass), Personalausweisen und Aufenthaltstiteln (eAT),
/// jeweils über die ICAO-Anwendung mit dem Schlüssel aus der MRZ (PACE bzw. BAC). Nicht bei vorläufigen und
/// Kinderreisepässen (in Deutschland ohne Chip) und nicht bei Führerscheinen (anderer Standard, ISO 18013).
/// Gilt für Handy (NFC) und PC (Lesen über das gekoppelte Handy).
pub fn chip_moeglich(type_id: &str, dokumenttyp: Option<&str>) -> bool {
    match (type_id, dokumenttyp.unwrap_or("")) {
        ("passport", "" | "passport" | "service_passport" | "diplomatic_passport") => true,
        ("identity_card", "" | "id_card" | "passport" | "residence_permit") => true,
        _ => false,
    }
}

/// Ergebnis von [`lies_pass`] als JSON (Weg über Kotlin in die Oberfläche und übers Netz zum PC):
/// `{"mrz": [Zeilen], "foto": Base64, "art": "jpeg"|"jp2"|"", "fotoFehler": Text}` bzw. `{"error": Schlüssel, "detail": Text}`.
pub fn ergebnis_json(r: Result<ChipDaten, ChipFehler>) -> String {
    use base64::Engine as _;
    match r {
        Ok(d) => {
            let (foto, art) = match &d.foto {
                Some(f) => (base64::engine::general_purpose::STANDARD.encode(&f.daten), if f.art == BildArt::Jpeg { "jpeg" } else { "jp2" }),
                None => (String::new(), ""),
            };
            serde_json::json!({"mrz": d.mrz, "foto": foto, "art": art, "fotoFehler": d.foto_fehler.unwrap_or_default()}).to_string()
        }
        Err(e) => serde_json::json!({"error": e.schluessel(), "detail": e.to_string()}).to_string(),
    }
}

// ---- Chip-Simulation (Gegenstelle für Tests) ----------------------------------------------------

/// Simulierter Pass-Chip mit Musterdaten: beantwortet SELECT (Anwendung), GET CHALLENGE, EXTERNAL AUTHENTICATE,
/// auf Wunsch EF.CardAccess und PACE (MSE:Set AT, GENERAL AUTHENTICATE), danach nur noch gesicherte
/// SELECT/READ BINARY und prüft dabei jede MAC und den SSC wie ein echter Chip.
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
        /// Bereichsparameter, wenn der Chip PACE anbietet (EF.CardAccess vorhanden)
        pub pace: Option<u8>,
        /// BAC ablehnen (6A88) wie Pässe, die nur PACE kennen
        pub nur_pace: bool,
        /// Zugangsnummer (CAN) für PACE mit Passwortreferenz 2
        pub can: Option<String>,
        mrz_info: String,
        mf_gewaehlt: bool,
        pace_lauf: Option<PaceLauf>,
    }

    /// Zustand des Chips während PACE.
    struct PaceLauf { oid: Vec<u8>, kurve: Kurve, passwort: Passwort, schritt: u8, s: BigUint, g_neu: Punkt, pk_chip_e: Punkt, pk_pcd_e: Punkt, ks: (Vec<u8>, Vec<u8>) }

    impl ChipSim {
        pub fn neu(nummer: &str, geburt: &str, ablauf: &str, dateien: Vec<([u8; 2], Vec<u8>)>) -> Self {
            let (k_enc, k_mac) = bac_schluessel(&mrz_info(nummer, geburt, ablauf));
            ChipSim { k_enc, k_mac, rnd_ic: [0x46, 0x08, 0xF9, 0x19, 0x88, 0x70, 0x22, 0x12],
                k_ic: [0x0B, 0x4F, 0x80, 0x32, 0x3E, 0xB3, 0x19, 0x1C, 0xB0, 0x49, 0x70, 0xCB, 0x40, 0x52, 0x79, 0x0B],
                dateien, anwendung: false, challenge: None, sitzung: None, gewaehlt: None, abbruch_nach: None, mac_verfaelschen: false, apdus: 0,
                pace: None, nur_pace: false, can: None, mrz_info: mrz_info(nummer, geburt, ablauf), mf_gewaehlt: false, pace_lauf: None }
        }

        /// EF.CardAccess mit einem PACEInfo (ECDH-GM, AES-128).
        fn card_access(&self) -> Vec<u8> {
            let oid = [&PACE_ECDH_GM[..], &[0x02]].concat();
            tlv(0x31, &tlv(0x30, &[tlv(0x06, &oid), tlv(0x02, &[0x02]), tlv(0x02, &[self.pace.unwrap_or(13)])].concat()))
        }

        /// Ein Schritt von GENERAL AUTHENTICATE auf Chipseite.
        fn pace_schritt(&mut self, daten: &[u8]) -> Vec<u8> {
            let Some(lauf) = self.pace_lauf.as_mut() else { return vec![0x69, 0x85] };
            let kv = lauf.kurve.clone();
            let laenge = 16;
            // feste „Zufallswerte“ des Chips
            let sk_map = zahl("0A1B2C3D4E5F60718293A4B5C6D7E8F90123456789ABCDEF0123456789ABCDEF") % &kv.n;
            let sk_e = zahl("1F2E3D4C5B6A79880123456789ABCDEFFEDCBA98765432100F1E2D3C4B5A6978") % &kv.n;
            let ok = |inhalt: Vec<u8>| [tlv(0x7C, &inhalt), vec![0x90, 0x00]].concat();
            match lauf.schritt {
                0 => {
                    lauf.s = BigUint::from_bytes_be(&[0x3F, 0x00, 0xC4, 0xD3, 0x9D, 0x15, 0x3F, 0x2B, 0x2A, 0x21, 0x4A, 0x07, 0x8D, 0x89, 0x9B, 0x22]);
                    let k_pi = kdf(&lauf.passwort.schluessel(), 3, laenge);
                    let mut s16 = lauf.s.to_bytes_be();
                    while s16.len() < 16 { s16.insert(0, 0); }
                    lauf.schritt = 1;
                    ok(tlv(0x80, &aes_cbc(&k_pi, &[0u8; 16], &s16, true)))
                }
                1 => {
                    let pk = kv.dekodieren(tlv_pfad(daten, &[0x81]).unwrap_or_default());
                    if pk.is_none() { return vec![0x6A, 0x80]; }
                    lauf.g_neu = kv.addieren(&kv.mal(&lauf.s, &kv.basis()), &kv.mal(&sk_map, &pk));
                    lauf.schritt = 2;
                    ok(tlv(0x82, &kv.kodieren(&kv.mal(&sk_map, &kv.basis()))))
                }
                2 => {
                    lauf.pk_pcd_e = kv.dekodieren(tlv_pfad(daten, &[0x83]).unwrap_or_default());
                    if lauf.pk_pcd_e.is_none() { return vec![0x6A, 0x80]; }
                    lauf.pk_chip_e = kv.mal(&sk_e, &lauf.g_neu);
                    let k = kv.fest(&kv.mal(&sk_e, &lauf.pk_pcd_e).unwrap().0);
                    lauf.ks = (kdf(&k, 1, laenge), kdf(&k, 2, laenge));
                    lauf.schritt = 3;
                    ok(tlv(0x84, &kv.kodieren(&lauf.pk_chip_e)))
                }
                _ => {
                    let marke = |pk: &Punkt| cmac(&lauf.ks.1, &tlv(0x7F49, &[tlv(0x06, &lauf.oid), tlv(0x86, &kv.kodieren(pk))].concat()))[..8].to_vec();
                    if tlv_pfad(daten, &[0x85]) != Some(&marke(&lauf.pk_chip_e)[..]) { self.pace_lauf = None; return vec![0x63, 0x00]; }
                    let antwort = ok(tlv(0x86, &marke(&lauf.pk_pcd_e)));
                    self.sitzung = Some(Sitzung { ks_enc: lauf.ks.0.clone(), ks_mac: lauf.ks.1.clone(), ssc: 0, aes: true });
                    self.pace_lauf = None;
                    antwort
                }
            }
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
            let verfaelschen = self.mac_verfaelschen;
            let s = self.sitzung.as_mut().unwrap();
            s.ssc = s.ssc.wrapping_add(1);
            let mut koerper = vec![];
            if !daten.is_empty() {
                let mut w = vec![0x01];
                w.extend(s.chiffre(&s.polstern(daten), true));
                koerper.extend(tlv(0x87, &w));
            }
            koerper.extend(tlv(0x99, &sw.to_be_bytes()));
            let mut cc = s.mac(&koerper);
            if verfaelschen { cc[0] ^= 1; }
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
            let mut n = s.polstern(&a[..4]);
            let (mut daten, mut le, mut cc) = (vec![], None, None);
            for (tag, wert, ganz) in tlv_liste(koerper) {
                match tag {
                    0x87 => { n.extend_from_slice(ganz); daten = entpolster(&s.chiffre(&wert[1..], false)).ok()?; }
                    0x97 => { n.extend_from_slice(ganz); le = Some(if wert[0] == 0 { 256 } else { wert[0] as usize }); }
                    0x8E => cc = Some(wert.to_vec()),
                    _ => {}
                }
            }
            if s.mac(&n)[..] != cc?[..] { return None; }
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
                    0xA4 if p1 == 0x04 => {
                        self.anwendung = daten[..] == [0xA0, 0x00, 0x00, 0x02, 0x47, 0x10, 0x01];
                        self.antwort_gesichert(&[], if self.anwendung { 0x9000 } else { 0x6A82 })
                    }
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
                // EF.CardAccess im MF
                (Some(0x00), Some(0xA4)) if a.get(2) == Some(&0x02) => {
                    self.mf_gewaehlt = self.pace.is_some() && a.get(5..7) == Some(&[0x01, 0x1C][..]);
                    Ok(if self.mf_gewaehlt { vec![0x90, 0x00] } else { vec![0x6A, 0x82] })
                }
                (Some(0x00), Some(0xB0)) if self.mf_gewaehlt => {
                    let ca = self.card_access();
                    let off = ((a[2] as usize) << 8) | a[3] as usize;
                    let le = if a[4] == 0 { 256 } else { a[4] as usize };
                    if off >= ca.len() { return Ok(vec![0x6B, 0x00]); }
                    Ok([&ca[off..(off + le).min(ca.len())], &[0x90, 0x00]].concat())
                }
                (Some(0x00), Some(0x22)) if self.pace.is_some() && a.get(2..4) == Some(&[0xC1, 0xA4][..]) => {
                    let lc = a[4] as usize;
                    let teile = &a[5..5 + lc];
                    let Some(oid) = tlv_pfad(teile, &[0x80]) else { return Ok(vec![0x6A, 0x80]) };
                    let param = tlv_pfad(teile, &[0x84]).and_then(|p| p.first().copied()).unwrap_or(0);
                    let Some(kv) = kurve(param) else { return Ok(vec![0x6A, 0x80]) };
                    let passwort = match tlv_pfad(teile, &[0x83]).and_then(|p| p.first().copied()) {
                        Some(0x01) => Passwort::Mrz(self.mrz_info.clone()),
                        Some(0x02) => match &self.can { Some(c) => Passwort::Can(c.clone()), None => return Ok(vec![0x6A, 0x80]) },
                        _ => return Ok(vec![0x6A, 0x80]),
                    };
                    self.pace_lauf = Some(PaceLauf { oid: oid.to_vec(), kurve: kv, passwort, schritt: 0, s: BigUint::ZERO, g_neu: None, pk_chip_e: None, pk_pcd_e: None, ks: (vec![], vec![]) });
                    Ok(vec![0x90, 0x00])
                }
                (Some(0x00 | 0x10), Some(0x86)) => {
                    let lc = a[4] as usize;
                    let inhalt = tlv_pfad(&a[5..5 + lc], &[0x7C]).unwrap_or_default().to_vec();
                    Ok(self.pace_schritt(&inhalt))
                }
                (Some(0x00), Some(0x82)) if self.nur_pace => Ok(vec![0x6A, 0x88]),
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
                    self.sitzung = Some(Sitzung { ks_enc: ableiten(&seed, 1).to_vec(), ks_mac: ableiten(&seed, 2).to_vec(), ssc: u64::from_be_bytes(ssc) as u128, aes: false });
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
        assert_eq!(sitzung.ssc, u64::from_be_bytes(a8("887022120C06C226")) as u128);
        assert!(!sitzung.aes);
    }

    /// Anhang D.4: Secure Messaging (SELECT EF.COM, READ BINARY 4 Byte, READ BINARY 18 Byte).
    #[test]
    fn icao_d4_secure_messaging() {
        let mut s = Sitzung { ks_enc: h("979EC13B1CBFE9DCD01AB0FED307EAE5"), ks_mac: h("F1CB1F1FB5ADF208806B89DC579DC1F8"), ssc: u64::from_be_bytes(a8("887022120C06C226")) as u128, aes: false };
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

    /// RFC 4493, Beispiele 1–4 (AES-128-CMAC).
    #[test]
    fn cmac_rfc4493() {
        let k = h("2b7e151628aed2a6abf7158809cf4f3c");
        let m = h("6bc1bee22e409f96e93d7e117393172a ae2d8a571e03ac9c9eb76fac45af8e51 30c81c46a35ce411e5fbc1191a0a52ef f69f2445df4f9b17ad2b417be66c3710");
        assert_eq!(cmac(&k, &[])[..], h("bb1d6929e95937287fa37d129b756746")[..]);
        assert_eq!(cmac(&k, &m[..16])[..], h("070a16b46b4d4144f79bdd9dd04a287c")[..]);
        assert_eq!(cmac(&k, &m[..40])[..], h("dfa66747de9ae63030ca32611497c827")[..]);
        assert_eq!(cmac(&k, &m)[..], h("51f0bebf7e3b9d92fc49741779363cfe")[..]);
    }

    /// Bereichsparameter stimmen: G liegt auf der Kurve, n · G ist der unendlich ferne Punkt.
    #[test]
    fn kurven_parameter() {
        for id in [12u8, 13, 15] {
            let k = kurve(id).unwrap();
            assert!(k.auf_kurve(&k.g), "Kurve {id}: G nicht auf der Kurve");
            assert_eq!(k.mal(&k.n, &k.basis()), None, "Kurve {id}: n·G ≠ O");
            let (a, b) = (BigUint::from(12345u32), BigUint::from(678910u32));
            assert_eq!(k.mal(&a, &k.mal(&b, &k.basis())), k.mal(&b, &k.mal(&a, &k.basis())));
        }
    }

    /// ICAO Doc 9303 Teil 11, Anhang G.1: PACE mit ECDH Generic Mapping (brainpoolP256r1, AES-128).
    #[test]
    fn icao_g1_pace_ecdh_gm() {
        let info = mrz_info("T22000129", "640812", "101031");
        let k_pi = kdf(&Sha1::digest(info.as_bytes()), 3, 16);
        assert_eq!(hexs(&k_pi), "89DED1B26624EC1E634C1989302849DD");
        let s = aes_cbc(&k_pi, &[0u8; 16], &h("95A3A016522EE98D01E76CB6B98B42C3"), false);
        assert_eq!(hexs(&s), "3F00C4D39D153F2B2A214A078D899B22");
        let kv = kurve(13).unwrap();
        let sk_map = zahl("7F4EF07B9EA82FD78AD689B38D0BC78CF21F249D953BC46F4C6E19259C010F99");
        assert_eq!(hexs(&kv.kodieren(&kv.mal(&sk_map, &kv.basis()))),
                   "047ACF3EFC982EC45565A4B155129EFBC74650DCBFA6362D896FC70262E0C2CC5E544552DCB6725218799115B55C9BAA6D9F6BC3A9618E70C25AF71777A9C4922D");
        let pk_chip_map = kv.dekodieren(&h("04824FBA91C9CBE26BEF53A0EBE7342A3BF178CEA9F45DE0B70AA601651FBA3F5730D8C879AAA9C9F73991E61B58F4D52EB87A0A0C709A49DC63719363CCD13C54"));
        assert!(pk_chip_map.is_some());
        let hh = kv.mal(&sk_map, &pk_chip_map);
        assert_eq!(hexs(&kv.kodieren(&hh)),
                   "0460332EF2450B5D247EF6D3868397D398852ED6E8CAF6FFEEF6BF85CA57057FD50840CA7415BAF3E43BD414D35AA4608B93A2CAF3A4E3EA4E82C9C13D03EB7181");
        let g_neu = kv.addieren(&kv.mal(&BigUint::from_bytes_be(&s), &kv.basis()), &hh);
        assert_eq!(hexs(&kv.kodieren(&g_neu)),
                   "048CED63C91426D4F0EB1435E7CB1D74A46723A0AF21C89634F65A9AE87A9265E28C879506743F8611AC33645C5B985C80B5F09A0B83407C1B6A4D857AE76FE522");
        let sk_e = zahl("A73FB703AC1436A18E0CFA5ABB3F7BEC7A070E7A6788486BEE230C4A22762595");
        let pk_e = kv.mal(&sk_e, &g_neu);
        assert_eq!(hexs(&kv.kodieren(&pk_e)),
                   "042DB7A64C0355044EC9DF190514C625CBA2CEA48754887122F3A5EF0D5EDD301C3556F3B3B186DF10B857B58F6A7EB80F20BA5DC7BE1D43D9BF850149FBB36462");
        let pk_chip_e = kv.dekodieren(&h("049E880F842905B8B3181F7AF7CAA9F0EFB743847F44A306D2D28C1D9EC65DF6DB7764B22277A2EDDC3C265A9F018F9CB852E111B768B326904B59A0193776F094"));
        let k = kv.fest(&kv.mal(&sk_e, &pk_chip_e).unwrap().0);
        assert_eq!(hexs(&k), "28768D20701247DAE81804C9E780EDE582A9996DB4A315020B2733197DB84925");
        let (ks_enc, ks_mac) = (kdf(&k, 1, 16), kdf(&k, 2, 16));
        assert_eq!(hexs(&ks_enc), "F5F0E35C0D7161EE6724EE513A0D9A7F");
        assert_eq!(hexs(&ks_mac), "FE251C7858B356B24514B3BD5F4297D1");
        let oid = h("04007F00070202040202");
        let marke = |pk: &Punkt| cmac(&ks_mac, &tlv(0x7F49, &[tlv(0x06, &oid), tlv(0x86, &kv.kodieren(pk))].concat()))[..8].to_vec();
        assert_eq!(hexs(&marke(&pk_chip_e)), "C2B0BD78D94BA866");
        assert_eq!(hexs(&marke(&pk_e)), "3ABB9674BCE93C08");
    }

    /// Ganzer Ablauf mit PACE gegen einen Chip, der BAC ablehnt (wie ein Dienstpass), auf brainpoolP256r1 und P-256.
    #[test]
    fn simulation_nur_pace() {
        for param in [13u8, 12] {
            let jpeg = muster_jpeg();
            let mut chip = ChipSim::neu("C01X00T47", "640812", "270228", ChipSim::musterpass(&MUSTER, &jpeg));
            chip.pace = Some(param);
            chip.nur_pace = true;
            let d = lies_pass(&mut chip, "C01X00T47", "640812", "270228").unwrap();
            assert_eq!(d.mrz, MUSTER.iter().map(|s| s.to_string()).collect::<Vec<_>>());
            assert_eq!(d.foto.expect("Foto").daten, jpeg);
        }
        // falsches Geburtsdatum: PACE scheitert an der Marke, BAC wird abgelehnt
        let mut chip = ChipSim::neu("C01X00T47", "640812", "270228", ChipSim::musterpass(&MUSTER, &muster_jpeg()));
        chip.pace = Some(13);
        chip.nur_pace = true;
        assert_eq!(lies_pass(&mut chip, "C01X00T47", "640813", "270228").unwrap_err(), ChipFehler::Zugang);
        // PACE angeboten und BAC erlaubt: PACE wird genommen
        let mut chip = ChipSim::neu("C01X00T47", "640812", "270228", ChipSim::musterpass(&MUSTER, &muster_jpeg()));
        chip.pace = Some(13);
        assert!(lies_pass(&mut chip, "C01X00T47", "640812", "270228").is_ok());
    }

    /// PACE mit der Zugangsnummer (CAN) wie bei Ausweiskarten; falsche CAN und Chip ohne PACE werden abgelehnt.
    #[test]
    fn simulation_can() {
        let jpeg = muster_jpeg();
        let mut chip = ChipSim::neu("C01X00T47", "640812", "270228", ChipSim::musterpass(&MUSTER, &jpeg));
        chip.pace = Some(13);
        chip.can = Some("123456".into());
        let d = lies_zugang(&mut chip, "CAN|123456").unwrap();
        assert_eq!(d.mrz, MUSTER.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(d.foto.expect("Foto").daten, jpeg);
        let mut chip = ChipSim::neu("C01X00T47", "640812", "270228", ChipSim::musterpass(&MUSTER, &jpeg));
        chip.pace = Some(13);
        chip.can = Some("123456".into());
        assert_eq!(lies_zugang(&mut chip, "CAN|654321").unwrap_err(), ChipFehler::Zugang);
        // ohne PACE (nur BAC): mit CAN kein Zugang, mit MRZ schon
        let mut chip = ChipSim::neu("C01X00T47", "640812", "270228", ChipSim::musterpass(&MUSTER, &jpeg));
        assert_eq!(lies_zugang(&mut chip, "CAN|123456").unwrap_err(), ChipFehler::Zugang);
        let mut chip = ChipSim::neu("C01X00T47", "640812", "270228", ChipSim::musterpass(&MUSTER, &jpeg));
        assert!(lies_zugang(&mut chip, "C01X00T47|640812|270228").is_ok());
        assert_eq!(lies_zugang(&mut chip, "kaputt").unwrap_err(), ChipFehler::Zugang);
    }

    #[test]
    fn chip_bei_paessen_und_ausweisen() {
        assert!(chip_moeglich("passport", Some("passport")));
        assert!(chip_moeglich("passport", None));
        assert!(!chip_moeglich("passport", Some("child_passport")));
        assert!(chip_moeglich("identity_card", Some("residence_permit")));
        assert!(!chip_moeglich("identity_card", Some("driving_licence")));
        assert!(!chip_moeglich("visa", None));
    }

    #[test]
    fn pace_wahl_aus_card_access() {
        // zwei SecurityInfos: Chip Authentication (nicht PACE) und PACE ECDH-GM AES-128 auf brainpoolP256r1
        let ca = h("3123 300D060804007F0007020202020101 3012060A04007F0007020204020202010202010D");
        assert_eq!(pace_wahl(&ca), Some((h("04007F00070202040202"), 13)));
        // nur Integrated Mapping: nicht unterstützt
        let ca = h("3114 3012060A04007F0007020204040202010202010D");
        assert_eq!(pace_wahl(&ca), None);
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
