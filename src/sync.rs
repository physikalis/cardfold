//! Abgleich im lokalen Netz (ohne Server, ohne Internet).
//!
//! - Nur private Adressen (10/8, 172.16/12, 192.168/16, 169.254/16, fc00::/7, fe80::/10, Loopback).
//! - Jedes Gerät hat je Tresor einen eigenen X25519-Schlüssel (privat nur im eigenen, verschlüsselten
//!   Tresor). Die öffentlichen Schlüssel aller gekoppelten Geräte stehen im Tresor und werden mit abgeglichen.
//! - Verbindung: Noise XX (X25519, ChaCha20-Poly1305, BLAKE2s, Bibliothek `snow`). Nur Geräte aus der
//!   Geräteliste werden angenommen.
//! - Kopplung: achtstelliger Code (oder QR-Code) → SPAKE2 → gemeinsamer Schlüssel → Noise XXpsk3.
//!   Ein falscher Code kostet den Angreifer einen Verbindungsversuch; nach 5 Fehlversuchen endet das Angebot.
//! - Inhalt: der ganze Tresor als KDBX (Einmalpasswort), Zusammenführen mit der KeePass-Logik
//!   (`Database::merge`) auf dem Hauptthread.
//! - Finden: UDP-Rundruf, verschlüsselt mit dem gemeinsamen Gruppengeheimnis (ChaCha20-Poly1305); iPhone und iPad,
//!   die ohne Sonderrecht keine Rundrufe senden dürfen, über Bonjour (`_cardfold._tcp`).
//! - Im offenen WLAN bleibt auch die Kennung des Tresors verborgen (siehe `kopf_kennung`), und der eigene
//!   Geräteschlüssel geht erst hinaus, wenn die Gegenstelle als gekoppeltes Gerät erkannt ist.
//! - Trennt das Netz die Geräte voneinander (Hotel, Schule) oder sperrt die Firewall, gibt es weitere Wege: USB-Kabel
//!   und eigenes WLAN des PCs (`ZUSATZWEGE`), gemerkte Adressen und den Rückruf („R“) beim Koppeln.
//! - Ausweis-Chip über das Handy: der PC bittet ein gekoppeltes Handy, einen Pass- bzw. Ausweis-Chip per NFC zu
//!   lesen (eigene Verbindungsart „C“, siehe Abschnitt „Ausweis-Chip“ unten).

use base64::Engine as _;
use blake2::digest::{KeyInit, Mac};
use blake2::{Blake2s256, Blake2sMac256, Digest};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

pub const UDP_PORT: u16 = 47820;
pub const TCP_PORT: u16 = 47821;
const NOISE_SYNC: &str = "Noise_XX_25519_ChaChaPoly_BLAKE2s";
const NOISE_PAIR: &str = "Noise_XXpsk3_25519_ChaChaPoly_BLAKE2s";
const PROLOGUE_SYNC: &[u8] = b"cardfold-sync-1";
const PROLOGUE_PAIR: &[u8] = b"cardfold-pair-1";
/// Dienstname für Bonjour (iPhone/iPad melden sich so im Netz).
const BONJOUR: &[u8] = b"\x09_cardfold\x04_tcp\x05local\0";
/// Platzhalteradresse für Wege ohne Netzadresse (USB-Kabel); der Port ist nur eine laufende Nummer.
pub const USB_IP: Ipv4Addr = Ipv4Addr::new(127, 0, 0, 77);

/// Zusätzliche Wege zu Geräten, die das Programm selbst kennt (USB-Kabel, Geräte im eigenen WLAN): Name und Adresse.
pub static ZUSATZWEGE: std::sync::OnceLock<fn() -> Vec<(String, SocketAddr)>> = std::sync::OnceLock::new();
/// Verbindet zu einer Platzhalteradresse aus `ZUSATZWEGE`; `None` = gewöhnliche Netzadresse.
pub static WAEHLER: std::sync::OnceLock<fn(SocketAddr) -> Option<std::io::Result<TcpStream>>> = std::sync::OnceLock::new();

fn verbinden(addr: SocketAddr, zeit: Duration) -> std::io::Result<TcpStream> {
    if let Some(r) = WAEHLER.get().and_then(|f| f(addr)) { return r; }
    TcpStream::connect_timeout(&addr, zeit)
}

/// Anzeige des Ortes: Netzadresse oder „USB“.
pub fn ort_text(a: &SocketAddr) -> String { if a.ip() == IpAddr::V4(USB_IP) { "USB".into() } else { a.ip().to_string() } }

/// Liegt die Adresse in einem Netz, in dem dieses Gerät gerade ist? Gemerkte Adressen aus anderen Netzen werden
/// nicht angerufen. Tunnel (WireGuard) haben auf Handys die Maske /32, dann ist jede gemerkte Adresse möglich.
fn im_eigenen_netz(ip: IpAddr) -> bool {
    let IpAddr::V4(z) = ip else { return false };
    if_addrs::get_if_addrs().unwrap_or_default().iter().any(|i| match &i.addr {
        if_addrs::IfAddr::V4(v) => { let m = u32::from(v.netmask); (m == u32::MAX && !v.ip.is_loopback()) || (u32::from(v.ip) & m) == (u32::from(z) & m) }
        _ => false,
    })
}

/// Tresorkennung im Kopf einer Verbindung, für Mitleser jedes Mal anders: Zufall und Prüfsumme mit dem Gruppengeheimnis.
fn kopf_kennung(g: &Group) -> String {
    let n = random::<8>();
    format!("~{}{}", hex(&n), hex(&kopf_summe(&g.secret, &n)))
}
fn kopf_summe(secret: &[u8], n: &[u8]) -> Vec<u8> { let mut d = b"cardfold-kopf-1".to_vec(); d.extend_from_slice(n); mac(secret, &d)[..16].to_vec() }
/// Gehört die Kennung aus einem Kopf zu dieser Gruppe? Ältere Fassungen senden sie im Klartext.
fn kopf_passt(kennung: &str, sync_id: &str, secret: &[u8]) -> bool {
    if !kennung.starts_with('~') { return kennung == sync_id; }
    let b: Vec<u8> = (1..kennung.len().saturating_sub(1)).step_by(2).filter_map(|i| kennung.get(i..i + 2).and_then(|x| u8::from_str_radix(x, 16).ok())).collect();
    b.len() == 24 && kopf_summe(secret, &b[..8]) == b[8..]
}

/// Rundruf verschlüsseln bzw. öffnen: „CFS2“, 12 Byte Zufall, ChaCha20-Poly1305.
fn ruf_schluessel(secret: &[u8]) -> chacha20poly1305::ChaCha20Poly1305 {
    use chacha20poly1305::KeyInit as _;
    chacha20poly1305::ChaCha20Poly1305::new(chacha20poly1305::Key::from_slice(&mac(secret, b"cardfold-ruf-2")))
}
fn ruf_zu(secret: &[u8], body: &[u8]) -> Vec<u8> {
    use chacha20poly1305::aead::Aead as _;
    let n = random::<12>();
    let mut p = b"CFS2".to_vec();
    p.extend_from_slice(&n);
    p.extend(ruf_schluessel(secret).encrypt(chacha20poly1305::Nonce::from_slice(&n), body).expect("Rundruf"));
    p
}
fn ruf_auf(secret: &[u8], p: &[u8]) -> Option<Vec<u8>> {
    use chacha20poly1305::aead::Aead as _;
    if p.len() < 32 || !p.starts_with(b"CFS2") { return None; }
    ruf_schluessel(secret).decrypt(chacha20poly1305::Nonce::from_slice(&p[4..16]), &p[16..]).ok()
}

const PROLOGUE_CHIP: &[u8] = b"cardfold-chip-1";
const MAX_MSG: usize = 64 * 1024 * 1024;
const AUTO_GAP: Duration = Duration::from_secs(20);
const PAIR_TIME: Duration = Duration::from_secs(300);
/// Ein Vertipper zählt doppelt, wenn Anruf und Rückruf zugleich laufen; bei acht Ziffern bleibt Raten aussichtslos.
const MAX_FEHLVERSUCHE: u32 = 10;

fn b64(b: &[u8]) -> String { base64::engine::general_purpose::STANDARD.encode(b) }
fn unb64(s: &str) -> Vec<u8> { base64::engine::general_purpose::STANDARD.decode(s).unwrap_or_default() }
fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }
fn now_s() -> i64 { chrono::Utc::now().timestamp() }
fn random<const N: usize>() -> [u8; N] { let mut b = [0u8; N]; getrandom::fill(&mut b).expect("Zufall"); b }

pub fn this_kind() -> &'static str { if cfg!(any(target_os = "android", target_os = "ios")) { "phone" } else { "pc" } }

pub fn digest_hex(b: &[u8]) -> String { hex(&Blake2s256::digest(b)) }

/// Nur Adressen im eigenen Netz (und Loopback für Tests).
pub fn is_private(ip: IpAddr) -> bool {
    match ip {
        // 100.64/10: manche Hotels, Mobilfunkrouter und Tunnel vergeben diesen Bereich statt 10/8 oder 192.168/16
        IpAddr::V4(a) => a.is_private() || a.is_link_local() || a.is_loopback() || (a.octets()[0] == 100 && a.octets()[1] & 0xc0 == 64),
        IpAddr::V6(a) => {
            if let Some(v4) = a.to_ipv4_mapped() { return is_private(IpAddr::V4(v4)); }
            let s = a.segments()[0];
            a.is_loopback() || (s & 0xfe00) == 0xfc00 || (s & 0xffc0) == 0xfe80
        }
    }
}

/// Eigene private IPv4-Adressen mit Rundrufadresse.
pub fn local_addrs() -> Vec<(Ipv4Addr, Ipv4Addr)> {
    let mut out = vec![];
    if let Ok(list) = if_addrs::get_if_addrs() {
        for i in list {
            if let if_addrs::IfAddr::V4(v) = i.addr {
                if v.ip.is_loopback() || !is_private(IpAddr::V4(v.ip)) { continue; }
                let bc = v.broadcast.unwrap_or_else(|| Ipv4Addr::from(u32::from(v.ip) | !u32::from(v.netmask)));
                out.push((v.ip, bc));
            }
        }
    }
    // 169.254.x.x (Netzwerkkabel ohne Router, Bluetooth, virtuelle Adapter) ist vom Handy aus nie erreichbar.
    // Gibt es eine echte Heimnetzadresse, fallen diese weg; sonst stünden sie vorn im QR-Code und das Handy
    // wartete bei jeder einzelnen vier Sekunden, bevor es die richtige Adresse versucht.
    if out.iter().any(|(ip, _)| !ip.is_link_local()) { out.retain(|(ip, _)| !ip.is_link_local()); }
    out
}


/// Achtstelliger Kopplungscode, z. B. „4821 0937“.
pub fn new_pair_code() -> String {
    let n = u64::from_le_bytes(random::<8>()) % 100_000_000;
    format!("{:04} {:04}", n / 10_000, n % 10_000)
}
fn norm_code(c: &str) -> String { c.chars().filter(|c| c.is_ascii_digit()).collect() }

// ---- Daten im Tresor --------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Identity { pub device_id: String, pub name: String, pub private: Vec<u8>, pub public: Vec<u8>, pub install_id: String }

impl Identity {
    pub fn generate(name: &str, install_id: &str) -> Identity {
        let kp = snow::Builder::new(NOISE_SYNC.parse().unwrap()).generate_keypair().expect("Schlüssel");
        Identity { device_id: hex(&random::<8>()), name: name.into(), private: kp.private, public: kp.public, install_id: install_id.into() }
    }
    pub fn to_json(&self) -> String {
        serde_json::json!({"id": self.device_id, "name": self.name, "private": b64(&self.private), "public": b64(&self.public), "install": self.install_id}).to_string()
    }
    pub fn from_json(s: &str) -> Option<Identity> {
        let v: serde_json::Value = serde_json::from_str(s).ok()?;
        Some(Identity { device_id: v["id"].as_str()?.into(), name: v["name"].as_str().unwrap_or("").into(), private: unb64(v["private"].as_str()?),
                        public: unb64(v["public"].as_str()?), install_id: v["install"].as_str().unwrap_or("").into() })
    }
    pub fn as_member(&self) -> Member { Member { id: self.device_id.clone(), name: self.name.clone(), public: self.public.clone(), added: now_s(), removed: None, renamed: 0, kind: this_kind().into() } }
}

#[derive(Clone, Debug)]
pub struct Group { pub sync_id: String, pub secret: Vec<u8> }

impl Group {
    pub fn generate() -> Group { Group { sync_id: hex(&random::<16>()), secret: random::<32>().to_vec() } }
    pub fn to_json(&self) -> String { serde_json::json!({"id": self.sync_id, "secret": b64(&self.secret)}).to_string() }
    pub fn from_json(s: &str) -> Option<Group> {
        let v: serde_json::Value = serde_json::from_str(s).ok()?;
        Some(Group { sync_id: v["id"].as_str()?.into(), secret: unb64(v["secret"].as_str()?) })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Member { pub id: String, pub name: String, pub public: Vec<u8>, pub added: i64, pub removed: Option<i64>, pub renamed: i64, pub kind: String }

impl Member {
    /// Aktiv, solange keine Entfernung nach dem (letzten) Hinzufügen vorliegt; neu koppeln macht wieder aktiv.
    pub fn active(&self) -> bool { self.removed.is_none_or(|r| r < self.added) }
    fn to_value(&self) -> serde_json::Value {
        let mut v = serde_json::json!({"id": self.id, "name": self.name, "public": b64(&self.public), "added": self.added, "renamed": self.renamed, "kind": self.kind});
        if let Some(r) = self.removed { v["removed"] = r.into(); }
        v
    }
    fn from_value(v: &serde_json::Value) -> Option<Member> {
        Some(Member { id: v["id"].as_str()?.into(), name: v["name"].as_str().unwrap_or("").into(), public: unb64(v["public"].as_str()?),
                      added: v["added"].as_i64().unwrap_or(0), removed: v["removed"].as_i64(), renamed: v["renamed"].as_i64().unwrap_or(0), kind: v["kind"].as_str().unwrap_or("pc").into() })
    }
}

pub fn members_from_json(s: Option<&str>) -> Vec<Member> {
    s.and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok()).and_then(|v| v.as_array().map(|a| a.iter().filter_map(Member::from_value).collect())).unwrap_or_default()
}
pub fn members_to_json(m: &[Member]) -> String {
    let mut m = m.to_vec();
    m.sort_by(|a, b| a.id.cmp(&b.id));
    serde_json::Value::Array(m.iter().map(Member::to_value).collect()).to_string()
}

// ---- Ausweis-Chip: Nachrichten ----------------------------------------------------------
//
// Verbindungsart „C“ (eine TCP-Verbindung je Anfrage, nur im eigenen Netz):
//   PC → Handy   „C“, Protokollversion (1 Byte), Länge und Kennung der Abgleichsgruppe (wie beim Abgleich).
//   Handy → PC   ein Statusbyte ohne Inhalt: O = weiter, G = Tresor gesperrt, T = Tresor dort nicht geöffnet,
//                K = kein Chipleser (z. B. ein PC), B = schon eine Anfrage offen, V = Version unbekannt.
//                Ein altes Cardfold kennt „C“ nicht und schließt die Verbindung (PC meldet „veraltet“).
//   Danach Noise XX mit den Geräteschlüsseln des Tresors (Prolog „cardfold-chip-1“) und der Gruß wie beim
//   Abgleich; beide Seiten nehmen nur gekoppelte, aktive Geräte mit passendem Schlüssel an. Alles Weitere
//   ist verschlüsselt (JSON, Feld „v“ = Protokollversion):
//   PC → Handy   {"typ":"chip-anfrage","v":1,"id","dokument","nummer","geburt","ablauf","can","frist"}
//   Handy → PC   {"typ":"chip-angenommen","v":1,"id"} (wahlweise), dann genau eine Schlussnachricht:
//                {"typ":"chip-antwort","v":1,"id","daten":{…JSON des Chips…}} oder
//                {"typ":"chip-absage","v":1,"id","grund","text"}.
//   Zeitlimit: „frist“ Sekunden (höchstens 120) ab Eingang; danach sagt das Handy mit „zeitlimit“ ab.
//   Abbrechen: der PC schließt die Verbindung; das Handy bemerkt es und meldet `Event::ChipEnde`.

pub const CHIP_VERSION: u8 = 1;
/// Längste Wartezeit des Handys auf Annahme und Lesen (Sekunden).
pub const CHIP_FRIST: u64 = 120;
/// So lange sucht der PC ein gekoppeltes Handy im Netz (Handys rufen alle 15 s).
const CHIP_SUCHE: Duration = Duration::from_secs(16);

/// Gründe einer Absage (Feld „grund“); die Oberfläche übersetzt sie.
pub mod grund {
    pub const ABGELEHNT: &str = "abgelehnt";
    pub const GESPERRT: &str = "gesperrt";
    pub const ABBRUCH: &str = "abbruch";
    pub const ZEITLIMIT: &str = "zeitlimit";
    /// Lesefehler des Chips; „text“ = Übersetzungsschlüssel (chipErr…).
    pub const CHIP: &str = "chip";
    pub const FEHLER: &str = "fehler";
    // nur am PC, ohne Antwort des Handys
    pub const KEIN_HANDY: &str = "kein_handy";
    pub const NICHT_ERREICHBAR: &str = "nicht_erreichbar";
    pub const TRESOR_ZU: &str = "tresor_zu";
    pub const KEIN_LESER: &str = "kein_leser";
    pub const BESETZT: &str = "besetzt";
    pub const VERSION: &str = "version";
    pub const VERALTET: &str = "veraltet";
}

/// Anfrage des PCs: Zugangsdaten (MRZ-Angaben bzw. CAN), Dokumenttyp, Kennung, Frist in Sekunden.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChipAnfrage { pub id: String, pub dokument: String, pub nummer: String, pub geburt: String, pub ablauf: String, pub can: String, pub frist: u64 }

fn nur_ziffern(s: &str, n: usize) -> bool { s.len() == n && s.bytes().all(|b| b.is_ascii_digit()) }

impl ChipAnfrage {
    /// Neue Anfrage mit zufälliger Kennung; `f` = [Nummer, Geburtsdatum JJMMTT, Ablaufdatum JJMMTT, CAN].
    pub fn neu(dokument: &str, f: [String; 4]) -> ChipAnfrage {
        let [nummer, geburt, ablauf, can] = f;
        ChipAnfrage { id: hex(&random::<8>()), dokument: dokument.into(), nummer, geburt, ablauf, can, frist: CHIP_FRIST }
    }

    /// Zugangsdaten für den Chip: „Nummer|JJMMTT|JJMMTT“, wenn alle MRZ-Angaben da sind, sonst „CAN|123456“.
    pub fn zugang(&self) -> Option<String> {
        if !self.nummer.is_empty() && nur_ziffern(&self.geburt, 6) && nur_ziffern(&self.ablauf, 6) { Some(format!("{}|{}|{}", self.nummer, self.geburt, self.ablauf)) }
        else if nur_ziffern(&self.can, 6) { Some(format!("CAN|{}", self.can)) }
        else { None }
    }

    pub fn to_json(&self) -> String {
        serde_json::json!({"typ": "chip-anfrage", "v": CHIP_VERSION, "id": self.id, "dokument": self.dokument, "nummer": self.nummer,
                           "geburt": self.geburt, "ablauf": self.ablauf, "can": self.can, "frist": self.frist}).to_string()
    }

    /// Prüft streng: bekannte Version, Kennung, nur gültige Zugangsdaten (sonst Fehler, die Anfrage wird verworfen).
    pub fn from_json(b: &[u8]) -> Result<ChipAnfrage, String> {
        let v: serde_json::Value = serde_json::from_slice(b).map_err(|e| e.to_string())?;
        if v["typ"].as_str() != Some("chip-anfrage") { return Err("keine Chip-Anfrage".into()); }
        if !v["v"].as_u64().is_some_and(|n| n >= 1 && n <= CHIP_VERSION as u64) { return Err("Protokollversion unbekannt".into()); }
        let t = |k: &str| v[k].as_str().unwrap_or("").to_string();
        let a = ChipAnfrage { id: t("id"), dokument: t("dokument"), nummer: t("nummer"), geburt: t("geburt"), ablauf: t("ablauf"), can: t("can"),
                              frist: v["frist"].as_u64().unwrap_or(CHIP_FRIST) };
        if a.id.is_empty() || a.id.len() > 64 || !a.id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') { return Err("Kennung ungültig".into()); }
        if a.dokument.len() > 40 || a.nummer.len() > 20 || !a.nummer.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()) { return Err("Dokumentdaten ungültig".into()); }
        if (!a.geburt.is_empty() && !nur_ziffern(&a.geburt, 6)) || (!a.ablauf.is_empty() && !nur_ziffern(&a.ablauf, 6)) || (!a.can.is_empty() && !nur_ziffern(&a.can, 6)) {
            return Err("Zugangsdaten ungültig".into());
        }
        if a.frist == 0 || a.frist > CHIP_FRIST { return Err("Frist ungültig".into()); }
        if a.zugang().is_none() { return Err("Zugangsdaten fehlen".into()); }
        Ok(a)
    }
}

/// Absage mit Grund (siehe [`grund`]) und Zusatztext (Fehlermeldung bzw. Übersetzungsschlüssel).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChipAbsage { pub grund: String, pub text: String }

impl ChipAbsage {
    pub fn neu(grund: &str, text: &str) -> ChipAbsage { ChipAbsage { grund: grund.into(), text: text.into() } }
}

/// Nachricht des Handys an den PC.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChipAntwort {
    /// Der Nutzer hat angenommen, das Handy liest.
    Angenommen,
    /// JSON des Chips (`pass_chip::ergebnis_json`, Lichtbild möglichst schon als JPEG).
    Daten(String),
    Absage(ChipAbsage),
}

pub fn chip_nachricht(id: &str, a: &ChipAntwort) -> String {
    let v = match a {
        ChipAntwort::Angenommen => serde_json::json!({"typ": "chip-angenommen", "v": CHIP_VERSION, "id": id}),
        ChipAntwort::Daten(j) => match serde_json::from_str::<serde_json::Value>(j) {
            Ok(d) if d.is_object() => serde_json::json!({"typ": "chip-antwort", "v": CHIP_VERSION, "id": id, "daten": d}),
            _ => serde_json::json!({"typ": "chip-absage", "v": CHIP_VERSION, "id": id, "grund": grund::CHIP, "text": "chipErrData"}),
        },
        ChipAntwort::Absage(x) => serde_json::json!({"typ": "chip-absage", "v": CHIP_VERSION, "id": id, "grund": x.grund, "text": x.text}),
    };
    v.to_string()
}

/// Nachricht des Handys lesen: (Kennung, Inhalt). Unbekannte Arten oder Versionen sind Fehler, kein Absturz.
pub fn chip_nachricht_lesen(b: &[u8]) -> Result<(String, ChipAntwort), String> {
    let v: serde_json::Value = serde_json::from_slice(b).map_err(|e| e.to_string())?;
    if !v["v"].as_u64().is_some_and(|n| n >= 1 && n <= CHIP_VERSION as u64) { return Err("Protokollversion unbekannt".into()); }
    let id = v["id"].as_str().ok_or("Kennung fehlt")?.to_string();
    let a = match v["typ"].as_str() {
        Some("chip-angenommen") => ChipAntwort::Angenommen,
        Some("chip-antwort") if v["daten"].is_object() => ChipAntwort::Daten(v["daten"].to_string()),
        Some("chip-absage") => ChipAntwort::Absage(ChipAbsage::neu(v["grund"].as_str().unwrap_or(grund::FEHLER), v["text"].as_str().unwrap_or(""))),
        _ => return Err("unbekannte Nachricht".into()),
    };
    Ok((id, a))
}

// ---- Laufzeit ---------------------------------------------------------------------------

/// Stand eines geöffneten Tresors, den die Netzwerkfäden benutzen dürfen.
#[derive(Clone)]
pub struct Snapshot {
    pub group: Group,
    pub me: Identity,
    pub members: Vec<Member>,
    pub vault_name: String,
    pub fingerprint: String,
    pub transfer: Arc<(Vec<u8>, String)>,
}

#[derive(Debug)]
pub enum Event {
    /// Fassung eines anderen Geräts empfangen: auf dem Hauptthread einarbeiten.
    Received { sync_id: String, from: String, from_name: String, bytes: Vec<u8>, pw: String },
    /// Sitzung beendet (auch wenn nichts zu tun war).
    Done { sync_id: String, from_name: String, exchanged: bool },
    /// Gastgeber: ein neues Gerät wurde gekoppelt.
    PairedHost { sync_id: String, member: Member },
    /// Neues Gerät: Kopplung gelungen, Tresor empfangen.
    Joined { group: Group, members: Vec<Member>, vault_name: String, host_name: String, me: Identity, bytes: Vec<u8>, pw: String },
    PairFailed(String),
    /// Kopplungsangebot im Netz gefunden.
    Found { label: String, addr: SocketAddr },
    Error(String),
    /// Kein Gerät erreicht. `getrennt`: Rufe anderer Geräte kommen an, Verbindungen aber nicht (WLAN trennt die Geräte).
    /// `grund`: Ein Gerät war da, der Abgleich brach aber ab.
    NichtErreicht { sync_id: String, getrennt: bool, grund: Option<String> },
    /// Handy: ein gekoppelter PC möchte einen Ausweis-Chip lesen lassen; Antwort mit [`Engine::chip_antworten`].
    ChipGefragt { sync_id: String, von: String, anfrage: ChipAnfrage },
    /// Handy: die offene Chip-Anfrage endete ohne Schlussantwort von hier (PC hat abgebrochen, Zeitlimit).
    ChipEnde { id: String, grund: String },
    /// PC: das Handy hat die eigene Anfrage angenommen und liest jetzt.
    ChipAngenommen { id: String, handy: String },
    /// PC: Ergebnis der eigenen Anfrage (JSON des Chips wie `pass_chip::ergebnis_json`) oder Absage.
    ChipErgebnis { id: String, handy: String, ergebnis: Result<String, ChipAbsage> },
}

/// Eigener Beitritt, der auf den Rückruf des Gastgebers wartet.
#[derive(Clone)]
struct Beitritt {
    code: String, me: Identity, bis: Instant,
    /// Gewählte Adressen; leer = der Gastgeber ruft an (USB-Kabel)
    ziele: Vec<IpAddr>,
    /// Anrufer, zu denen der Code nicht passt (fremder Gastgeber im selben Netz): nicht noch einmal annehmen
    abgewiesen: HashSet<IpAddr>,
}

/// Woran ein Anruf endete.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Ende {
    /// Keine Verbindung
    Weg,
    /// Verbunden, aber im Handschlag aufgelegt (gesperrt, anderer Tresor, ältere Fassung)
    Aufgelegt,
    /// Nach dem Handschlag oder mit klarem Grund
    Sitzung,
}
type Anruf = Result<(), (Ende, String)>;

/// Letzter Versuch über einen Zusatzweg: Zeit, eigener Stand, Erfolg.
type Versuch = (Instant, String, bool);

struct PairOffer { sync_id: String, code: String, until: Instant, failures: u32 }

struct Inner {
    vaults: Mutex<HashMap<String, Snapshot>>,
    peers: Mutex<HashMap<String, SocketAddr>>,
    busy: Mutex<HashSet<String>>,
    last_auto: Mutex<HashMap<String, Instant>>,
    offer: Mutex<Option<PairOffer>>,
    announce_now: Mutex<bool>,
    tcp_port: u16,
    udp_port: u16,
    udp: Mutex<Option<Arc<UdpSocket>>>,
    cb: Box<dyn Fn(Event) + Send + Sync>,
    /// Dieses Gerät nimmt Chip-Anfragen an (Handy mit NFC).
    chip_leser: AtomicBool,
    /// Gruppen, deren Tresor hier geöffnet war und jetzt gesperrt ist (Absagegrund „gesperrt“).
    gesperrt: Mutex<HashMap<String, Vec<u8>>>,
    /// Weitere bekannte Adressen je Gerät (neueste zuerst) und die Datei, in der sie stehen
    orte: Mutex<HashMap<String, Vec<SocketAddr>>>,
    merker: Mutex<Option<std::path::PathBuf>>,
    /// Zuletzt gehörte Rufe je Tresor und Adresse
    gehoert: Mutex<HashMap<(String, IpAddr), Instant>>,
    /// Adressen, die auf einen Verbindungsversuch gar nicht geantwortet haben
    stumm: Mutex<HashMap<IpAddr, Instant>>,
    /// Ruf eines Geräts mit demselben Stand: nichts auszutauschen (Zeit, Gerätename)
    gleich: Mutex<HashMap<String, (Instant, String)>>,
    geantwortet: Mutex<HashMap<String, Instant>>,
    erfolg: Mutex<HashMap<String, Instant>>,
    /// Fassung der Gegenstellen: `true` = älter (Tresorkennung nur im Klartext), `false` = kennt die verborgene Kennung
    alt: Mutex<HashMap<SocketAddr, bool>>,
    beitritt: Mutex<Option<Beitritt>>,
    versuche: Mutex<HashMap<String, Versuch>>,
    /// Kopplungsansicht offen: Zusatzwege als gefundene Geräte melden
    suche: AtomicBool,
    /// Handy: offene Chip-Anfrage (Kennung, Kanal zum wartenden Verbindungsfaden); höchstens eine zugleich.
    chip_offen: Mutex<Option<(String, mpsc::Sender<ChipAntwort>)>>,
    /// PC: laufende eigene Chip-Anfragen mit der Verbindung zum Abbrechen.
    chip_laeufe: Mutex<HashMap<String, Option<Arc<TcpStream>>>>,
}

#[derive(Clone)]
pub struct Engine { inner: Arc<Inner> }

impl Engine {
    /// Startet Empfang (TCP) und Rundruf (UDP). `bind` = 0.0.0.0 im Betrieb, 127.0.0.1 für Tests.
    pub fn start(bind: IpAddr, tcp_port: u16, udp_port: u16, cb: impl Fn(Event) + Send + Sync + 'static) -> std::io::Result<Engine> {
        let mut listener = TcpListener::bind((bind, tcp_port)).or_else(|_| TcpListener::bind((bind, 0)))?;
        let tcp_port = listener.local_addr()?.port();
        let udp = if udp_port == 0 { None } else { udp_socket(udp_port).ok().map(Arc::new) };
        let rufe = udp.is_some();
        let inner = Arc::new(Inner {
            vaults: Mutex::new(HashMap::new()), peers: Mutex::new(HashMap::new()), busy: Mutex::new(HashSet::new()), last_auto: Mutex::new(HashMap::new()),
            offer: Mutex::new(None), announce_now: Mutex::new(false), tcp_port, udp_port, udp: Mutex::new(udp), cb: Box::new(cb),
            chip_leser: AtomicBool::new(false), gesperrt: Mutex::new(HashMap::new()),
            orte: Mutex::new(HashMap::new()), merker: Mutex::new(None), gehoert: Mutex::new(HashMap::new()), stumm: Mutex::new(HashMap::new()), gleich: Mutex::new(HashMap::new()), geantwortet: Mutex::new(HashMap::new()), erfolg: Mutex::new(HashMap::new()),
            alt: Mutex::new(HashMap::new()), beitritt: Mutex::new(None), versuche: Mutex::new(HashMap::new()), suche: AtomicBool::new(false), chip_offen: Mutex::new(None), chip_laeufe: Mutex::new(HashMap::new()),
        });
        let e = Engine { inner };
        let a = e.clone();
        std::thread::Builder::new().name("abgleich-tcp".into()).spawn(move || {
            let mut fehler = 0u32;
            loop {
                match listener.accept() {
                    Ok((s, _)) => { fehler = 0; let a = a.clone(); std::thread::spawn(move || a.serve(s)); }
                    // iOS nimmt Apps im Hintergrund den Anschluss weg: dann denselben neu öffnen.
                    Err(_) => {
                        fehler += 1;
                        std::thread::sleep(Duration::from_millis(500));
                        if fehler >= 3 { if let Ok(l) = TcpListener::bind((bind, tcp_port)) { listener = l; } }
                    }
                }
            }
        })?;
        if rufe {
            let a = e.clone();
            std::thread::Builder::new().name("abgleich-udp".into()).spawn(move || a.udp_loop())?;
            let a = e.clone();
            std::thread::Builder::new().name("abgleich-ruf".into()).spawn(move || a.announce_loop())?;
        }
        if ZUSATZWEGE.get().is_some() {
            let a = e.clone();
            std::thread::Builder::new().name("abgleich-wege".into()).spawn(move || a.wege_loop())?;
        }
        Ok(e)
    }

    pub fn port(&self) -> u16 { self.inner.tcp_port }
    fn udp(&self) -> Option<Arc<UdpSocket>> { self.inner.udp.lock().unwrap().clone() }

    pub fn set_vault(&self, s: Snapshot) {
        self.inner.gesperrt.lock().unwrap().remove(&s.group.sync_id);
        self.inner.vaults.lock().unwrap().insert(s.group.sync_id.clone(), s);
        *self.inner.announce_now.lock().unwrap() = true;
    }
    pub fn remove_vault(&self, sync_id: &str) { self.inner.vaults.lock().unwrap().remove(sync_id); }
    /// Sperren: alle Tresore aus dem Netzdienst nehmen; eine offene Chip-Anfrage wird mit „gesperrt“ beantwortet.
    pub fn clear(&self) {
        let ids: Vec<(String, Vec<u8>)> = self.inner.vaults.lock().unwrap().drain().map(|(k, s)| (k, s.group.secret)).collect();
        self.inner.gesperrt.lock().unwrap().extend(ids);
        *self.inner.offer.lock().unwrap() = None;
        *self.inner.beitritt.lock().unwrap() = None;
        if let Some((_, tx)) = self.inner.chip_offen.lock().unwrap().as_ref() { let _ = tx.send(ChipAntwort::Absage(ChipAbsage::neu(grund::GESPERRT, ""))); }
    }

    pub fn peer_addr(&self, device_id: &str) -> Option<SocketAddr> { self.inner.peers.lock().unwrap().get(device_id).copied() }
    pub fn remember_peer(&self, device_id: &str, addr: SocketAddr) {
        // Über USB kommt der Anruf von 127.0.0.1; das ist nie die Adresse des anderen Geräts.
        if !is_private(addr.ip()) || (addr.ip().is_loopback() && addr.port() == self.inner.tcp_port) { return; }
        self.inner.peers.lock().unwrap().insert(device_id.into(), addr);
        self.ort_merken(device_id, &[addr]);
    }

    /// Datei für gemerkte Adressen (nur Gerätekennung und Netzadressen); vorhandene werden gelesen.
    pub fn set_merker(&self, datei: std::path::PathBuf) {
        if let Some(serde_json::Value::Object(o)) = std::fs::read_to_string(&datei).ok().and_then(|t| serde_json::from_str(&t).ok()) {
            let mut orte = self.inner.orte.lock().unwrap();
            for (k, v) in o { orte.insert(k, v.as_array().into_iter().flatten().filter_map(|a| a.as_str()?.parse().ok()).filter(|a: &SocketAddr| is_private(a.ip())).collect()); }
        }
        *self.inner.merker.lock().unwrap() = Some(datei);
    }

    fn ort_merken(&self, device_id: &str, neu: &[SocketAddr]) {
        let text = {
            let mut orte = self.inner.orte.lock().unwrap();
            let l = orte.entry(device_id.into()).or_default();
            let vorher = l.clone();
            for a in neu.iter().rev().filter(|a| is_private(a.ip()) && !a.ip().is_loopback()) { l.retain(|x| x != a); l.insert(0, *a); }
            l.truncate(6);
            if *l == vorher { return; }
            serde_json::to_string(&orte.iter().map(|(k, v)| (k.clone(), v.iter().map(|a| a.to_string()).collect::<Vec<_>>())).collect::<HashMap<_, _>>())
        };
        if let (Some(d), Ok(t)) = (self.inner.merker.lock().unwrap().as_ref(), text) { let _ = std::fs::write(d, t); }
    }

    /// Sofort mit allen bekannten Geräten abgleichen und im Netz rufen. Meldet nach einigen Sekunden, wenn keins erreichbar war.
    pub fn sync_now(&self, sync_id: &str) {
        let Some(s) = self.inner.vaults.lock().unwrap().get(sync_id).cloned() else { return };
        let andere: Vec<String> = s.members.iter().filter(|m| m.id != s.me.device_id && m.active()).map(|m| m.id.clone()).collect();
        if andere.is_empty() { self.announce(true, None); return; }
        let t0 = Instant::now();
        // Ein Gerät war erreichbar, der Abgleich brach aber ab: diesen Grund nennen statt „nicht erreichbar“.
        let grund: Arc<Mutex<Option<String>>> = Arc::default();
        let anrufen = |ziele: Vec<SocketAddr>| {
            let (a, sid, grund) = (self.clone(), sync_id.to_string(), grund.clone());
            std::thread::spawn(move || {
                for z in ziele {
                    match a.sync_client(&sid, z) {
                        Ok(()) => return,
                        Err((Ende::Sitzung, e)) => *grund.lock().unwrap() = Some(crate::i18n::tf("errSyncWith", &[("addr", &ort_text(&z)), ("error", &e)])),
                        Err(_) => {}
                    }
                }
            });
        };
        for id in andere {
            let mut ziele: Vec<SocketAddr> = self.peer_addr(&id).into_iter().collect();
            for o in self.inner.orte.lock().unwrap().get(&id).into_iter().flatten() { if !ziele.contains(o) && im_eigenen_netz(o.ip()) { ziele.push(*o); } }
            anrufen(ziele);
        }
        for (_, addr) in ZUSATZWEGE.get().map(|f| f()).unwrap_or_default() { anrufen(vec![addr]); }
        self.announce(true, None);
        #[cfg(not(target_os = "ios"))]
        { let a = self.clone(); std::thread::spawn(move || a.bonjour_suchen()); }
        let (a, sid) = (self.clone(), sync_id.to_string());
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_millis(250));
                if a.inner.erfolg.lock().unwrap().get(&sid).is_some_and(|t| *t >= t0) { return; }
                if t0.elapsed() < Duration::from_secs(9) || a.im_tausch(&sid) { continue; }
                break;
            }
            let gleich = a.inner.gleich.lock().unwrap().get(&sid).filter(|(t, _)| *t >= t0).map(|(_, n)| n.clone());
            let ev = match gleich {
                Some(from_name) => Event::Done { sync_id: sid, from_name, exchanged: false },
                None => Event::NichtErreicht { getrennt: a.getrennt(&sid), grund: grund.lock().unwrap().take(), sync_id: sid },
            };
            (a.inner.cb)(ev);
        });
    }

    /// Das Netz lässt Rufe durch, aber keine Verbindungen: Ein Gerät dieses Tresors ist zu hören, antwortet jedoch auf keinen Anruf.
    fn getrennt(&self, sync_id: &str) -> bool {
        let frisch = |t: &Instant| t.elapsed() < Duration::from_secs(60);
        let stumm = self.inner.stumm.lock().unwrap();
        self.inner.gehoert.lock().unwrap().iter().any(|((s, ip), t)| s == sync_id && frisch(t) && stumm.get(ip).is_some_and(frisch))
    }

    /// Läuft für diesen Tresor gerade eine Übertragung?
    fn im_tausch(&self, sync_id: &str) -> bool { let k = format!("T{sync_id} "); self.inner.busy.lock().unwrap().iter().any(|b| b.starts_with(&k)) }

    /// Ein Gerät wurde auf anderem Weg gefunden (Bonjour): still mit allen offenen Tresoren versuchen.
    pub fn nachbar(&self, addr: SocketAddr) {
        if !is_private(addr.ip()) || local_addrs().iter().any(|(ip, _)| IpAddr::V4(*ip) == addr.ip()) { return; }
        self.still_versuchen(addr);
    }

    fn still_versuchen(&self, addr: SocketAddr) {
        let snaps: Vec<Snapshot> = self.inner.vaults.lock().unwrap().values().cloned().collect();
        for s in snaps.iter().filter(|s| s.members.iter().any(|m| m.id != s.me.device_id && m.active())) {
            let key = format!("{addr} {}", s.group.sync_id);
            {
                let mut v = self.inner.versuche.lock().unwrap();
                let warten = |ok: bool| Duration::from_secs(if ok { 60 } else { 12 });
                if v.get(&key).is_some_and(|(t, fp, ok)| *fp == s.fingerprint && t.elapsed() < warten(*ok)) { continue; }
                v.insert(key.clone(), (Instant::now(), s.fingerprint.clone(), false));
            }
            let (a, sid) = (self.clone(), s.group.sync_id.clone());
            std::thread::spawn(move || { if a.sync_client(&sid, addr).is_ok() { if let Some(v) = a.inner.versuche.lock().unwrap().get_mut(&key) { v.2 = true; } } });
        }
    }

    /// Kopplungsansicht offen (eigener Beitritt): Geräte am USB-Kabel und im eigenen WLAN mit auflisten.
    pub fn set_suche(&self, an: bool) { self.inner.suche.store(an, Ordering::SeqCst); }

    /// USB-Kabel und eigenes WLAN: alle drei Sekunden nachsehen.
    fn wege_loop(&self) {
        loop {
            std::thread::sleep(Duration::from_secs(3));
            let (koppeln, suche) = (self.pairing_open(), self.inner.suche.load(Ordering::SeqCst));
            if !koppeln && !suche && self.inner.vaults.lock().unwrap().is_empty() { continue; }
            for (label, addr) in ZUSATZWEGE.get().map(|f| f()).unwrap_or_default() {
                if suche { (self.inner.cb)(Event::Found { label, addr }); }
                if koppeln { let a = self.clone(); std::thread::spawn(move || a.rueckruf(addr)); } else { self.still_versuchen(addr); }
            }
        }
    }

    /// Nach iPhones und iPads fragen (Bonjour, Antwort direkt an diesen Anschluss) und die Antwortenden anrufen.
    #[cfg(not(target_os = "ios"))]
    fn bonjour_suchen(&self) {
        let mut q = vec![0u8, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        q.extend_from_slice(BONJOUR);
        q.extend_from_slice(&[0, 12, 0x80, 1]); // PTR, Antwort bitte direkt
        let socks: Vec<UdpSocket> = local_addrs().iter().filter_map(|(ip, _)| {
            let s = socket2::SockRef::from(&UdpSocket::bind((*ip, 0)).ok()?).try_clone().ok()?;
            s.set_multicast_if_v4(ip).ok()?;
            let u: UdpSocket = s.into();
            u.send_to(&q, (Ipv4Addr::new(224, 0, 0, 251), 5353)).ok()?;
            u.set_read_timeout(Some(Duration::from_millis(300))).ok();
            Some(u)
        }).collect();
        let (ende, mut buf) = (Instant::now() + Duration::from_secs(2), [0u8; 1500]);
        while Instant::now() < ende && !socks.is_empty() {
            for u in &socks {
                let Ok((n, von)) = u.recv_from(&mut buf) else { continue };
                if n > 12 && buf[2] & 0x80 != 0 && buf[..n].windows(10).any(|w| w == &BONJOUR[..10]) { self.nachbar(SocketAddr::new(von.ip(), TCP_PORT)); }
            }
        }
    }

    pub fn sync_with(&self, sync_id: &str, addr: SocketAddr) { self.spawn_sync(sync_id, addr); }

    // ---- Kopplung ----

    pub fn offer_pairing(&self, sync_id: &str, code: &str) {
        *self.inner.offer.lock().unwrap() = Some(PairOffer { sync_id: sync_id.into(), code: norm_code(code), until: Instant::now() + PAIR_TIME, failures: 0 });
        *self.inner.announce_now.lock().unwrap() = true;
    }
    pub fn cancel_pairing(&self) { *self.inner.offer.lock().unwrap() = None; *self.inner.beitritt.lock().unwrap() = None; self.set_suche(false); }
    /// Das Angebot ist durch Zeitablauf erloschen (nicht durch Erfolg, Abbruch oder zu viele falsche Codes).
    pub fn pairing_abgelaufen(&self) -> bool { self.inner.offer.lock().unwrap().as_ref().is_some_and(|o| o.until <= Instant::now()) }
    pub fn pairing_open(&self) -> bool { self.inner.offer.lock().unwrap().as_ref().is_some_and(|o| o.until > Instant::now()) }

    /// Neues Gerät koppelt sich mit einem Gastgeber (Adressen aus QR-Code oder Rundruf).
    pub fn join(&self, addrs: Vec<SocketAddr>, code: &str, my_name: &str, install_id: &str) {
        self.join_as(addrs, code, Identity::generate(my_name, install_id));
    }

    /// Koppeln mit vorhandenem Geräteschlüssel (Gerät ist für diesen Tresor schon eingerichtet).
    pub fn join_as(&self, addrs: Vec<SocketAddr>, code: &str, me: Identity) {
        let a = self.clone();
        let code = norm_code(code);
        let b = Beitritt { code: code.clone(), me: me.clone(), bis: Instant::now() + Duration::from_secs(60), ziele: addrs.iter().map(|x| x.ip()).collect(), abgewiesen: HashSet::new() };
        *self.inner.beitritt.lock().unwrap() = Some(b);
        std::thread::spawn(move || {
            let mut last = crate::i18n::t("errSyncNoDevice");
            for addr in addrs {
                if !is_private(addr.ip()) { last = crate::i18n::tf("errSyncNotLocal", &[("addr", &addr.to_string())]); continue; }
                let falsch = crate::i18n::t("errSyncCodeWrong");
                match a.join_one(addr, &code, me.clone()) {
                    Ok(ev) => { a.beigetreten(ev); return; }
                    // Falscher Code: nicht auf einen Rückruf warten
                    Err(e) if e == falsch => { *a.inner.beitritt.lock().unwrap() = None; (a.inner.cb)(Event::PairFailed(e)); return; }
                    Err(e) => last = e,
                }
            }
            // Der Gastgeber kann uns oft erreichen, obwohl wir ihn nicht erreichen (Firewall, USB-Kabel, eigenes WLAN).
            loop {
                std::thread::sleep(Duration::from_millis(200));
                let mut b = a.inner.beitritt.lock().unwrap();
                match b.as_ref() {
                    Some(x) if x.me.device_id == me.device_id => if Instant::now() >= x.bis { if !x.abgewiesen.is_empty() { last = crate::i18n::t("errSyncCodeWrong"); } *b = None; break; },
                    _ => return, // per Rückruf erledigt, abgebrochen oder ersetzt
                }
            }
            (a.inner.cb)(Event::PairFailed(last));
        });
    }

    /// Beitritt melden, aber nur einmal (direkter Weg und Rückruf können sich überschneiden).
    fn beigetreten(&self, ev: Event) { if self.inner.beitritt.lock().unwrap().take().is_some() { (self.inner.cb)(ev); } }

    /// Gastgeber ruft das neue Gerät an; danach läuft die Kopplung wie sonst, mit demselben Code.
    fn rueckruf(&self, addr: SocketAddr) {
        if !is_private(addr.ip()) || !self.pairing_open() { return; }
        let key = format!("R{addr}");
        if !self.inner.busy.lock().unwrap().insert(key.clone()) { return; }
        let r = (|| {
            let mut s = verbinden(addr, Duration::from_secs(3)).ok()?;
            s.set_read_timeout(Some(Duration::from_secs(3))).ok();
            s.write_all(b"R").ok()?;
            let mut b = [0u8; 1];
            s.read_exact(&mut b).ok()?;
            if &b != b"J" { return None; }
            s.set_read_timeout(Some(Duration::from_secs(30))).ok();
            self.serve_pair(&mut s).err()
        })();
        self.inner.busy.lock().unwrap().remove(&key);
        if let Some(e) = r { (self.inner.cb)(Event::Error(e)); }
    }

    /// Neues Gerät: Anruf des Gastgebers annehmen, solange hier ein Beitritt läuft.
    fn serve_rueckruf(&self, s: &mut TcpStream, von: SocketAddr) -> Result<(), String> {
        let b = self.inner.beitritt.lock().unwrap().clone().filter(|b| b.bis > Instant::now() && !b.abgewiesen.contains(&von.ip()));
        s.write_all(if b.is_some() { b"J" } else { b"N" }).map_err(|e| e.to_string())?;
        let Some(b) = b else { return Ok(()) };
        s.set_read_timeout(Some(Duration::from_secs(30))).ok();
        match self.join_strom(s, SocketAddr::new(von.ip(), TCP_PORT), &b.code, b.me) {
            Ok(ev) => self.beigetreten(ev),
            Err(e) if e == crate::i18n::t("errSyncCodeWrong") => {
                // Nur der gewählte Gastgeber (oder der am Kabel) entscheidet; im offenen Netz kann auch ein fremder anrufen.
                let unser = b.ziele.is_empty() || b.ziele.contains(&von.ip()) || von.ip().is_loopback();
                let mut o = self.inner.beitritt.lock().unwrap();
                if unser { if o.take().is_some() { drop(o); (self.inner.cb)(Event::PairFailed(e)); } }
                else if let Some(o) = o.as_mut() { o.abgewiesen.insert(von.ip()); }
            }
            Err(e) => return Err(e),
        }
        Ok(())
    }

    fn join_one(&self, addr: SocketAddr, code: &str, me: Identity) -> Result<Event, String> {
        let mut s = verbinden(addr, Duration::from_secs(4)).map_err(|e| format!("{}: {e}", ort_text(&addr)))?;
        s.set_read_timeout(Some(Duration::from_secs(30))).ok();
        s.write_all(b"P").map_err(|e| e.to_string())?;
        self.join_strom(&mut s, addr, code, me)
    }

    fn join_strom(&self, mut s: &mut TcpStream, addr: SocketAddr, code: &str, me: Identity) -> Result<Event, String> {
        let psk = spake(&mut s, code)?;
        let mut t = handshake(&mut s, NOISE_PAIR, PROLOGUE_PAIR, &me.private, Some(&psk), true, None).map_err(|_| crate::i18n::t("errSyncCodeWrong"))?.0;
        send(&mut s, &mut t, serde_json::json!({"id": me.device_id, "name": me.name, "kind": this_kind()}).to_string().as_bytes())?;
        // Ob der Code stimmt, merkt erst der Gastgeber: Passt er nicht, legt er hier auf.
        let erste = recv(&mut s, &mut t).map_err(|_| crate::i18n::t("errSyncCodeWrong"))?;
        let head: serde_json::Value = serde_json::from_slice(&erste).map_err(|e| e.to_string())?;
        let body = recv(&mut s, &mut t)?;
        let (pw, bytes) = split_transfer(&body)?;
        let group = head["group"].as_str().and_then(Group::from_json).ok_or_else(|| crate::i18n::t("errSyncGroupMissing"))?;
        let members = members_from_json(head["members"].as_str());
        if let Some(h) = members.iter().find(|m| Some(m.id.as_str()) == head["host"].as_str()) { self.remember_peer(&h.id, addr); }
        Ok(Event::Joined { group, members, vault_name: head["vault"].as_str().unwrap_or("").into(), host_name: head["host_name"].as_str().unwrap_or("").into(), me, bytes, pw })
    }

    // ---- Verbindungen ----

    fn spawn_sync(&self, sync_id: &str, addr: SocketAddr) {
        if !is_private(addr.ip()) { return; }
        let a = self.clone();
        let sid = sync_id.to_string();
        std::thread::spawn(move || {
            if let Err(e) = a.sync_client(&sid, addr) { (a.inner.cb)(Event::Error(crate::i18n::tf("errSyncWith", &[("addr", &addr.to_string()), ("error", &e.1)]))); }
        });
    }

    fn sync_client(&self, sync_id: &str, addr: SocketAddr) -> Anruf {
        let snap = self.inner.vaults.lock().unwrap().get(sync_id).cloned().ok_or_else(|| (Ende::Sitzung, crate::i18n::t("errSyncVaultNotOpen")))?;
        let key = addr.to_string();
        if !self.inner.busy.lock().unwrap().insert(key.clone()) { return Ok(()); }
        let fassung = self.inner.alt.lock().unwrap().get(&addr).copied();
        let klar = fassung == Some(true);
        let mut r = self.sync_strom(&snap, addr, klar);
        // Eine ältere Fassung kennt die verborgene Kennung nicht und legt auf: einmal mit der einfachen versuchen.
        if fassung.is_none() && r.as_ref().is_err_and(|(ende, _)| *ende == Ende::Aufgelegt) {
            r = self.sync_strom(&snap, addr, true);
            if r.is_ok() { self.inner.alt.lock().unwrap().insert(addr, true); }
        }
        self.inner.busy.lock().unwrap().remove(&key);
        r
    }

    fn sync_strom(&self, snap: &Snapshot, addr: SocketAddr, klar: bool) -> Anruf {
        let mut s = verbinden(addr, Duration::from_secs(4)).map_err(|e| {
            use std::io::ErrorKind::{HostUnreachable, TimedOut};
            if matches!(e.kind(), TimedOut | HostUnreachable) { self.inner.stumm.lock().unwrap().insert(addr.ip(), Instant::now()); }
            (Ende::Weg, e.to_string())
        })?;
        self.inner.stumm.lock().unwrap().remove(&addr.ip());
        s.set_read_timeout(Some(Duration::from_secs(60))).ok();
        let kennung = if klar { snap.group.sync_id.clone() } else { kopf_kennung(&snap.group) };
        let mut head = vec![b'S', kennung.len() as u8];
        head.extend_from_slice(kennung.as_bytes());
        s.write_all(&head).map_err(|e| (Ende::Aufgelegt, e.to_string()))?;
        let (mut t, remote) = handshake(&mut s, NOISE_SYNC, PROLOGUE_SYNC, &snap.me.private, None, true, Some(&snap.members)).map_err(|e| (if e == crate::i18n::t("errSyncNotPaired") { Ende::Sitzung } else { Ende::Aufgelegt }, e))?;
        self.gruss_und_tausch(&mut s, &mut t, snap, addr, &remote).map_err(|e| (Ende::Sitzung, e))
    }

    fn gruss_und_tausch(&self, s: &mut TcpStream, t: &mut snow::TransportState, snap: &Snapshot, addr: SocketAddr, remote: &[u8]) -> Result<(), String> {
        send(s, t, hello(snap, self.inner.tcp_port).as_bytes())?;
        let h: serde_json::Value = serde_json::from_slice(&recv(s, t)?).map_err(|e| e.to_string())?;
        let peer = check_member(snap, &h, remote)?;
        if h["v"].as_u64().is_some_and(|v| v >= 2) { self.inner.alt.lock().unwrap().insert(addr, false); }
        self.orte_lernen(&peer.id, &h);
        self.remember_peer(&peer.id, addr);
        self.exchange(s, t, snap, &peer, h["fp"].as_str().unwrap_or(""), true)
    }

    /// Eigene Adressen der Gegenstelle (verschlüsselt im Gruß) für spätere Anrufe merken.
    fn orte_lernen(&self, id: &str, h: &serde_json::Value) {
        let port = h["port"].as_u64().unwrap_or(TCP_PORT as u64) as u16;
        let l: Vec<SocketAddr> = h["addrs"].as_array().into_iter().flatten().take(6).filter_map(|a| Some(SocketAddr::new(a.as_str()?.parse().ok()?, port))).collect();
        if !l.is_empty() { self.ort_merken(id, &l); }
    }

    fn serve(&self, mut s: TcpStream) {
        let Ok(peer_addr) = s.peer_addr() else { return };
        if !is_private(peer_addr.ip()) { return; }
        s.set_read_timeout(Some(Duration::from_secs(60))).ok();
        let mut kind = [0u8; 1];
        if s.read_exact(&mut kind).is_err() { return; }
        let r = match &kind {
            b"S" => self.serve_sync(&mut s, peer_addr),
            b"P" => self.serve_pair(&mut s),
            b"C" => self.serve_chip(&mut s),
            b"R" => self.serve_rueckruf(&mut s, peer_addr),
            _ => Err(crate::i18n::t("errSyncUnknownRequest")),
        };
        if let Err(e) = r { (self.inner.cb)(Event::Error(crate::i18n::tf("errSyncRequestFrom", &[("addr", &peer_addr.ip().to_string()), ("error", &e.to_string())]))); }
    }

    fn serve_sync(&self, s: &mut TcpStream, from: SocketAddr) -> Result<(), String> {
        // Für den Handschlag braucht es den eigenen Schlüssel; er hängt am Tresor. Da der Tresor erst mit der
        // ersten Nachricht feststeht, wird der Handschlag mit jedem geöffneten Tresor versucht, der passt:
        // Noise XX überträgt die Schlüssel verschlüsselt, der Responder muss seinen eigenen vorher wählen.
        // Lösung: die Kennung des Tresors kommt als Kopf, für Mitleser verborgen (`kopf_kennung`).
        let mut len = [0u8; 1];
        s.read_exact(&mut len).map_err(|e| e.to_string())?;
        let mut sid = vec![0u8; len[0] as usize];
        s.read_exact(&mut sid).map_err(|e| e.to_string())?;
        let sync_id = String::from_utf8_lossy(&sid).to_string();
        let snap = self.tresor_zum_kopf(&sync_id).ok_or_else(|| crate::i18n::t("errSyncVaultNotOpenHere"))?;
        let (mut t, remote) = handshake(s, NOISE_SYNC, PROLOGUE_SYNC, &snap.me.private, None, false, None)?;
        let h: serde_json::Value = serde_json::from_slice(&recv(s, &mut t)?).map_err(|e| e.to_string())?;
        let peer = check_member(&snap, &h, &remote)?;
        self.orte_lernen(&peer.id, &h);
        if let Some(p) = h["port"].as_u64() { self.remember_peer(&peer.id, SocketAddr::new(from.ip(), p as u16)); }
        send(s, &mut t, hello(&snap, self.inner.tcp_port).as_bytes())?;
        self.exchange(s, &mut t, &snap, &peer, h["fp"].as_str().unwrap_or(""), false)
    }

    fn tresor_zum_kopf(&self, kennung: &str) -> Option<Snapshot> { self.inner.vaults.lock().unwrap().values().find(|s| kopf_passt(kennung, &s.group.sync_id, &s.group.secret)).cloned() }

    fn exchange(&self, s: &mut TcpStream, t: &mut snow::TransportState, snap: &Snapshot, peer: &Member, their_fp: &str, first: bool) -> Result<(), String> {
        let key = format!("T{} {} {first}", snap.group.sync_id, peer.id);
        self.inner.busy.lock().unwrap().insert(key.clone());
        let r = self.tauschen(s, t, snap, peer, their_fp, first);
        if r.is_ok() { self.inner.erfolg.lock().unwrap().insert(snap.group.sync_id.clone(), Instant::now()); }
        self.inner.busy.lock().unwrap().remove(&key);
        r
    }

    fn tauschen(&self, s: &mut TcpStream, t: &mut snow::TransportState, snap: &Snapshot, peer: &Member, their_fp: &str, first: bool) -> Result<(), String> {
        let sync_id = snap.group.sync_id.clone();
        if their_fp == snap.fingerprint {
            (self.inner.cb)(Event::Done { sync_id, from_name: peer.name.clone(), exchanged: false });
            return Ok(());
        }
        let mine = join_transfer(&snap.transfer.1, &snap.transfer.0);
        let theirs = if first { send(s, t, &mine)?; recv(s, t)? } else { let r = recv(s, t)?; send(s, t, &mine)?; r };
        let (pw, bytes) = split_transfer(&theirs)?;
        (self.inner.cb)(Event::Received { sync_id: sync_id.clone(), from: peer.id.clone(), from_name: peer.name.clone(), bytes, pw });
        (self.inner.cb)(Event::Done { sync_id, from_name: peer.name.clone(), exchanged: true });
        Ok(())
    }

    fn serve_pair(&self, s: &mut TcpStream) -> Result<(), String> {
        let (sync_id, code) = {
            let o = self.inner.offer.lock().unwrap();
            let o = o.as_ref().filter(|o| o.until > Instant::now()).ok_or_else(|| crate::i18n::t("errSyncNoPairing"))?;
            (o.sync_id.clone(), o.code.clone())
        };
        let snap = self.inner.vaults.lock().unwrap().get(&sync_id).cloned().ok_or_else(|| crate::i18n::t("errSyncVaultNotOpen"))?;
        let psk = spake(s, &code)?;
        let (mut t, remote) = match handshake(s, NOISE_PAIR, PROLOGUE_PAIR, &snap.me.private, Some(&psk), false, None) {
            Ok(x) => x,
            Err(e) => {
                let mut o = self.inner.offer.lock().unwrap();
                if let Some(of) = o.as_mut() { of.failures += 1; if of.failures >= MAX_FEHLVERSUCHE { *o = None; (self.inner.cb)(Event::PairFailed(crate::i18n::t("errSyncTooManyCodes"))); } }
                return Err(crate::i18n::tf("errSyncPairRefused", &[("error", &e.to_string())]));
            }
        };
        let h: serde_json::Value = serde_json::from_slice(&recv(s, &mut t)?).map_err(|e| e.to_string())?;
        let member = Member { id: h["id"].as_str().ok_or_else(|| crate::i18n::t("errSyncDeviceIdMissing"))?.into(), name: h["name"].as_str().map(String::from).unwrap_or_else(|| crate::i18n::t("errSyncDefaultDevice")), public: remote, added: now_s(), removed: None, renamed: 0, kind: h["kind"].as_str().unwrap_or("pc").into() };
        let mut members = snap.members.clone();
        if !members.iter().any(|m| m.id == snap.me.device_id) { members.push(snap.me.as_member()); }
        members.retain(|m| m.id != member.id);
        members.push(member.clone());
        let head = serde_json::json!({"group": snap.group.to_json(), "members": members_to_json(&members), "vault": snap.vault_name, "host": snap.me.device_id, "host_name": snap.me.name});
        send(s, &mut t, head.to_string().as_bytes())?;
        send(s, &mut t, &join_transfer(&snap.transfer.1, &snap.transfer.0))?;
        *self.inner.offer.lock().unwrap() = None;
        (self.inner.cb)(Event::PairedHost { sync_id, member });
        Ok(())
    }

    // ---- Ausweis-Chip über das Handy ----

    /// Handy: Chip-Anfragen annehmen (nur mit NFC). Ohne das antwortet der Dienst „kein Chipleser“.
    pub fn set_chip_reader(&self, on: bool) { self.inner.chip_leser.store(on, Ordering::SeqCst); }

    /// Handy: Antwort auf die offene Anfrage `id` (Annahme, Daten oder Absage). `false`, wenn sie nicht mehr offen ist.
    pub fn chip_antworten(&self, id: &str, a: ChipAntwort) -> bool {
        match self.inner.chip_offen.lock().unwrap().as_ref() {
            Some((offen, tx)) if offen == id => tx.send(a).is_ok(),
            _ => false,
        }
    }

    /// Handy: Kennung der offenen Anfrage, falls eine läuft.
    pub fn chip_offen(&self) -> Option<String> { self.inner.chip_offen.lock().unwrap().as_ref().map(|(id, _)| id.clone()).filter(|id| !id.is_empty()) }

    /// PC: ein gekoppeltes Handy dieses Tresors bitten, den Chip zu lesen. Ergebnis als `ChipErgebnis`
    /// (vorher ggf. `ChipAngenommen`). Gesucht wird unter den aktiven Handys der Geräteliste, die im Netz bekannt sind;
    /// ist noch keins bekannt, ruft der PC und wartet bis zu 16 s auf den Rundruf der Handys.
    pub fn chip_anfragen(&self, sync_id: &str, anfrage: ChipAnfrage) {
        let a = self.clone();
        let sid = sync_id.to_string();
        self.inner.chip_laeufe.lock().unwrap().insert(anfrage.id.clone(), None);
        std::thread::spawn(move || {
            let id = anfrage.id.clone();
            let (handy, ergebnis) = a.chip_client(&sid, &anfrage);
            let abgebrochen = a.inner.chip_laeufe.lock().unwrap().remove(&id).is_none();
            let ergebnis = if abgebrochen { Err(ChipAbsage::neu(grund::ABBRUCH, "")) } else { ergebnis };
            (a.inner.cb)(Event::ChipErgebnis { id, handy, ergebnis });
        });
    }

    /// PC: eigene Anfrage abbrechen. Die Senderichtung wird geschlossen; das Handy bemerkt das Ende des Stroms,
    /// beendet das Lesen und schließt seinerseits, worauf der wartende Faden hier mit „abgebrochen“ endet.
    /// Dieselbe Verbindung (Arc), keine Kopie per `try_clone`: deren `shutdown` scheitert unter Windows mitunter (10057).
    pub fn chip_abbrechen(&self, id: &str) {
        if let Some(Some(s)) = self.inner.chip_laeufe.lock().unwrap().remove(id) { let _ = s.shutdown(std::net::Shutdown::Write); }
    }

    fn chip_abgebrochen(&self, id: &str) -> bool { !self.inner.chip_laeufe.lock().unwrap().contains_key(id) }

    fn chip_client(&self, sync_id: &str, anfrage: &ChipAnfrage) -> (String, Result<String, ChipAbsage>) {
        let Some(snap) = self.inner.vaults.lock().unwrap().get(sync_id).cloned() else { return (String::new(), Err(ChipAbsage::neu(grund::FEHLER, &crate::i18n::t("errSyncVaultNotOpen")))) };
        let handys: Vec<Member> = snap.members.iter().filter(|m| m.id != snap.me.device_id && m.active() && m.kind == "phone").cloned().collect();
        if handys.is_empty() { return (String::new(), Err(ChipAbsage::neu(grund::KEIN_HANDY, ""))); }
        let ende = Instant::now() + CHIP_SUCHE;
        let mut versucht: HashSet<String> = HashSet::new();
        let mut letzter = (String::new(), ChipAbsage::neu(grund::NICHT_ERREICHBAR, ""));
        let mut gerufen = false;
        loop {
            if self.chip_abgebrochen(&anfrage.id) { return (String::new(), Err(ChipAbsage::neu(grund::ABBRUCH, ""))); }
            for m in &handys {
                if versucht.contains(&m.id) { continue; }
                let Some(addr) = self.peer_addr(&m.id) else { continue };
                versucht.insert(m.id.clone());
                match self.chip_bei(&snap, m, addr, anfrage) {
                    Ok(json) => return (m.name.clone(), Ok(json)),
                    // Das Handy hatte die Anfrage: seine Antwort gilt (abgelehnt, Zeitlimit, Lesefehler …).
                    Err((true, a)) => return (m.name.clone(), Err(a)),
                    // Vor der Anfrage gescheitert: nächstes Handy; der aussagekräftigste Grund bleibt.
                    Err((false, a)) => if a.grund != grund::NICHT_ERREICHBAR || letzter.1.grund == grund::NICHT_ERREICHBAR { letzter = (m.name.clone(), a); },
                }
            }
            if versucht.len() == handys.len() || Instant::now() >= ende { break; }
            if !gerufen { self.announce(true, None); gerufen = true; }
            std::thread::sleep(Duration::from_millis(300));
        }
        (letzter.0, Err(letzter.1))
    }

    /// Eine Anfrage an ein Handy. Fehler: (endgültig?, Absage); endgültig = das Handy hatte die Anfrage schon.
    fn chip_bei(&self, snap: &Snapshot, m: &Member, addr: SocketAddr, anfrage: &ChipAnfrage) -> Result<String, (bool, ChipAbsage)> {
        let fassung = self.inner.alt.lock().unwrap().get(&addr).copied();
        let klar = fassung == Some(true);
        match self.chip_strom(snap, m, addr, anfrage, klar) {
            // Eine ältere Fassung erkennt den Tresor nur an der einfachen Kennung.
            Err((false, a)) if fassung.is_none() && a.grund == grund::TRESOR_ZU => self.chip_strom(snap, m, addr, anfrage, true),
            r => r,
        }
    }

    fn chip_strom(&self, snap: &Snapshot, m: &Member, addr: SocketAddr, anfrage: &ChipAnfrage, klar: bool) -> Result<String, (bool, ChipAbsage)> {
        let vorher = |g: &str, t: String| (false, ChipAbsage::neu(g, &t));
        if !is_private(addr.ip()) { return Err(vorher(grund::NICHT_ERREICHBAR, format!("{addr}"))); }
        let strom = Arc::new(verbinden(addr, Duration::from_secs(4)).map_err(|e| vorher(grund::NICHT_ERREICHBAR, e.to_string()))?);
        {
            let mut l = self.inner.chip_laeufe.lock().unwrap();
            match l.get_mut(&anfrage.id) {
                Some(slot) => *slot = Some(strom.clone()),
                None => return Err((true, ChipAbsage::neu(grund::ABBRUCH, ""))),
            }
        }
        // `&TcpStream` liest und schreibt; so kann `chip_abbrechen` dieselbe Verbindung schließen.
        let mut s: &TcpStream = &strom;
        s.set_read_timeout(Some(Duration::from_secs(15))).ok();
        let sid = if klar { snap.group.sync_id.clone() } else { kopf_kennung(&snap.group) };
        let mut head = vec![b'C', CHIP_VERSION, sid.len() as u8];
        head.extend_from_slice(sid.as_bytes());
        s.write_all(&head).map_err(|e| vorher(grund::NICHT_ERREICHBAR, e.to_string()))?;
        // Statusbyte vor dem Handschlag; ein altes Cardfold kennt „C“ nicht und schließt die Verbindung.
        let mut st = [0u8; 1];
        if s.read_exact(&mut st).is_err() { return Err(vorher(grund::VERALTET, String::new())); }
        match &st {
            b"O" => {}
            b"G" => return Err(vorher(grund::GESPERRT, String::new())),
            b"T" => return Err(vorher(grund::TRESOR_ZU, String::new())),
            b"K" => return Err(vorher(grund::KEIN_LESER, String::new())),
            b"B" => return Err(vorher(grund::BESETZT, String::new())),
            b"V" => return Err(vorher(grund::VERSION, String::new())),
            _ => return Err(vorher(grund::VERALTET, String::new())),
        }
        let (mut t, remote) = handshake(&mut s, NOISE_SYNC, PROLOGUE_CHIP, &snap.me.private, None, true, Some(&snap.members)).map_err(|e| vorher(grund::FEHLER, e))?;
        send(&mut s, &mut t, hello(snap, self.inner.tcp_port).as_bytes()).map_err(|e| vorher(grund::FEHLER, e))?;
        let h: serde_json::Value = recv(&mut s, &mut t).and_then(|b| serde_json::from_slice(&b).map_err(|e| e.to_string())).map_err(|e| vorher(grund::FEHLER, e))?;
        let peer = check_member(snap, &h, &remote).map_err(|e| vorher(grund::FEHLER, e))?;
        if peer.id != m.id { return Err(vorher(grund::FEHLER, crate::i18n::t("errSyncOtherDevice"))); }
        send(&mut s, &mut t, anfrage.to_json().as_bytes()).map_err(|e| vorher(grund::FEHLER, e))?;
        // Ab hier hat das Handy die Anfrage: Fehler sind endgültig.
        let frist = Duration::from_secs(anfrage.frist.clamp(1, CHIP_FRIST));
        s.set_read_timeout(Some(frist + Duration::from_secs(15))).ok();
        let t0 = Instant::now();
        loop {
            let b = recv(&mut s, &mut t).map_err(|e| (true, if t0.elapsed() >= frist { ChipAbsage::neu(grund::ZEITLIMIT, "") } else { ChipAbsage::neu(grund::FEHLER, &e) }))?;
            let (id, a) = chip_nachricht_lesen(&b).map_err(|e| (true, ChipAbsage::neu(grund::FEHLER, &e)))?;
            if id != anfrage.id { continue; }
            match a {
                ChipAntwort::Angenommen => (self.inner.cb)(Event::ChipAngenommen { id, handy: peer.name.clone() }),
                ChipAntwort::Daten(j) => return Ok(j),
                ChipAntwort::Absage(x) => return Err((true, x)),
            }
        }
    }

    /// Handy: eingehende Chip-Anfrage. Erst ein Statusbyte (ohne Inhalt), dann Noise XX mit den Geräteschlüsseln.
    fn serve_chip(&self, s: &mut TcpStream) -> Result<(), String> {
        let mut v = [0u8; 2];
        s.read_exact(&mut v).map_err(io_text)?;
        let mut sid = vec![0u8; v[1] as usize];
        s.read_exact(&mut sid).map_err(io_text)?;
        let sync_id = String::from_utf8_lossy(&sid).to_string();
        let snap = self.tresor_zum_kopf(&sync_id);
        let (tx, rx) = mpsc::channel();
        let status = if v[0] == 0 || v[0] > CHIP_VERSION { b'V' }
            else if !self.inner.chip_leser.load(Ordering::SeqCst) { b'K' }
            else if snap.is_none() { if self.inner.gesperrt.lock().unwrap().iter().any(|(id, k)| kopf_passt(&sync_id, id, k)) { b'G' } else { b'T' } }
            else {
                let mut o = self.inner.chip_offen.lock().unwrap();
                if o.is_some() { b'B' } else { *o = Some((String::new(), tx)); b'O' }
            };
        let geschrieben = s.write_all(&[status]).map_err(|e| e.to_string());
        let Some(snap) = snap.filter(|_| status == b'O') else { return geschrieben };
        let r = geschrieben.and_then(|_| self.chip_dienst(s, &snap, rx));
        *self.inner.chip_offen.lock().unwrap() = None;
        r
    }

    fn chip_dienst(&self, s: &mut TcpStream, snap: &Snapshot, rx: mpsc::Receiver<ChipAntwort>) -> Result<(), String> {
        let (mut t, remote) = handshake(s, NOISE_SYNC, PROLOGUE_CHIP, &snap.me.private, None, false, None)?;
        let h: serde_json::Value = serde_json::from_slice(&recv(s, &mut t)?).map_err(|e| e.to_string())?;
        // Nur gekoppelte, aktive Geräte mit passendem Schlüssel; sonst endet die Verbindung hier.
        let peer = check_member(snap, &h, &remote)?;
        send(s, &mut t, hello(snap, self.inner.tcp_port).as_bytes())?;
        let anfrage = ChipAnfrage::from_json(&recv(s, &mut t)?)?;
        let id = anfrage.id.clone();
        if let Some(o) = self.inner.chip_offen.lock().unwrap().as_mut() { o.0 = id.clone(); }
        let ende = Instant::now() + Duration::from_secs(anfrage.frist.clamp(1, CHIP_FRIST));
        (self.inner.cb)(Event::ChipGefragt { sync_id: snap.group.sync_id.clone(), von: peer.name.clone(), anfrage });
        loop {
            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(ChipAntwort::Angenommen) => send(s, &mut t, chip_nachricht(&id, &ChipAntwort::Angenommen).as_bytes())?,
                Ok(a) => return send(s, &mut t, chip_nachricht(&id, &a).as_bytes()),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if Instant::now() >= ende {
                        let _ = send(s, &mut t, chip_nachricht(&id, &ChipAntwort::Absage(ChipAbsage::neu(grund::ZEITLIMIT, ""))).as_bytes());
                        (self.inner.cb)(Event::ChipEnde { id, grund: grund::ZEITLIMIT.into() });
                        return Ok(());
                    }
                    if gegenstelle_weg(s) {
                        (self.inner.cb)(Event::ChipEnde { id, grund: grund::ABBRUCH.into() });
                        return Ok(());
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err("Chip-Anfrage ohne Antwortkanal".into()),
            }
        }
    }

    // ---- Rundruf ----

    /// Ruf an alle im Netz, oder mit `antwort` nur für einen Tresor an ein Gerät. Die direkte Antwort lässt auch eine
    /// Firewall durch, die fremde Anfragen sperrt; der Anrufer baut daraufhin selbst die Verbindung auf.
    fn announce(&self, please: bool, antwort: Option<(&str, SocketAddr)>) {
        let Some(u) = self.udp() else { return };
        let mut packets: Vec<Vec<u8>> = vec![];
        for s in self.inner.vaults.lock().unwrap().values().filter(|s| antwort.is_none_or(|(id, _)| id == s.group.sync_id)) {
            let mut p = vec![please as u8 | (antwort.is_some() as u8) << 1];
            p.extend_from_slice(&self.inner.tcp_port.to_be_bytes());
            p.extend_from_slice(s.me.device_id.as_bytes());
            p.extend_from_slice(&s.fingerprint.as_bytes()[..16.min(s.fingerprint.len())]);
            packets.push(ruf_zu(&s.group.secret, &p));
        }
        if let Some((_, an)) = antwort { for p in &packets { let _ = u.send_to(p, an); } return; }
        if let Some(o) = self.inner.offer.lock().unwrap().as_ref().filter(|o| o.until > Instant::now()) {
            let _ = o;
            // Nur die Geräteart: Namen von Gerät und Tresor gehen niemanden im offenen WLAN etwas an.
            let name = if cfg!(target_os = "ios") { "iPhone/iPad" } else if cfg!(target_os = "android") { "Android" } else { "PC" };
            let mut p = b"CFP1".to_vec();
            p.extend_from_slice(&self.inner.tcp_port.to_be_bytes());
            p.extend_from_slice(name.as_bytes());
            packets.push(p);
        }
        let mut targets: Vec<Ipv4Addr> = local_addrs().into_iter().map(|(_, b)| b).collect();
        targets.push(Ipv4Addr::BROADCAST);
        targets.sort();
        targets.dedup();
        for p in &packets { for t in &targets { let _ = u.send_to(p, (*t, self.inner.udp_port)); } }
    }

    fn announce_loop(&self) {
        let mut last = Instant::now().checked_sub(Duration::from_secs(60)).unwrap_or_else(Instant::now);
        #[cfg(not(target_os = "ios"))]
        let mut runde = 0u32;
        loop {
            std::thread::sleep(Duration::from_millis(500));
            let now = std::mem::take(&mut *self.inner.announce_now.lock().unwrap());
            let pairing = self.pairing_open();
            let every = if pairing { Duration::from_secs(2) } else { Duration::from_secs(15) };
            if now || last.elapsed() >= every {
                if self.inner.vaults.lock().unwrap().is_empty() && !pairing { continue; }
                self.announce(false, None);
                // Alle 30 s auch nach iPhones und iPads fragen
                #[cfg(not(target_os = "ios"))]
                { runde += 1; if runde % 2 == 1 && !pairing { let a = self.clone(); std::thread::spawn(move || a.bonjour_suchen()); } }
                last = Instant::now();
            }
        }
    }

    fn udp_loop(&self) {
        let (mut buf, mut fehler) = ([0u8; 1500], 0u32);
        loop {
            let Some(u) = self.udp() else { return };
            let (n, from) = match u.recv_from(&mut buf) {
                Ok(x) => { fehler = 0; x }
                // Windows meldet so nur, dass ein Ziel eines früheren Rufs den Anschluss nicht offen hat.
                Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => continue,
                Err(_) => {
                    fehler += 1;
                    std::thread::sleep(Duration::from_millis(500));
                    if fehler >= 3 { if let Ok(n) = udp_socket(self.inner.udp_port) { *self.inner.udp.lock().unwrap() = Some(Arc::new(n)); } }
                    continue;
                }
            };
            if !is_private(from.ip()) { continue; }
            let p = &buf[..n];
            if p.starts_with(b"CFP1") && n >= 6 {
                if local_addrs().iter().any(|(ip, _)| IpAddr::V4(*ip) == from.ip()) && self.pairing_open() { continue; }
                let port = u16::from_be_bytes([p[4], p[5]]);
                (self.inner.cb)(Event::Found { label: String::from_utf8_lossy(&p[6..]).into(), addr: SocketAddr::new(from.ip(), port) });
                // Selbst beim Beitreten: kurz melden, damit der Gastgeber zurückrufen kann.
                if self.inner.beitritt.lock().unwrap().is_some() { let mut r = b"CFJ1".to_vec(); r.extend_from_slice(&self.inner.tcp_port.to_be_bytes()); let _ = u.send_to(&r, from); }
            } else if p.starts_with(b"CFJ1") && n == 6 && self.pairing_open() {
                let (a, addr) = (self.clone(), SocketAddr::new(from.ip(), u16::from_be_bytes([p[4], p[5]])));
                std::thread::spawn(move || a.rueckruf(addr));
            } else if p.starts_with(b"CFS2") {
                let snaps: Vec<Snapshot> = self.inner.vaults.lock().unwrap().values().cloned().collect();
                for s in snaps { if let Some(b) = ruf_auf(&s.group.secret, p) { self.ruf_gehoert(&s, &b, from); } }
            } else if p.starts_with(b"CFS1") && n == 4 + 1 + 2 + 8 + 16 + 16 + 16 {
                // Ältere Fassung: Kennungen im Klartext, mit Prüfsumme
                let (body, tag) = p.split_at(n - 16);
                let snaps: Vec<Snapshot> = self.inner.vaults.lock().unwrap().values().cloned().collect();
                for s in snaps {
                    if mac(&s.group.secret, body)[..16] != *tag { continue; }
                    let b = [&body[4..7], &body[15..47]].concat();
                    self.ruf_gehoert(&s, &b, from);
                }
            }
        }
    }

    /// Geprüfter Ruf eines Geräts: Schalter (1 = bitte, 2 = Antwort), Port, Gerätekennung, Anfang des Stands.
    fn ruf_gehoert(&self, s: &Snapshot, b: &[u8], from: SocketAddr) {
        if b.len() < 19 { return; }
        let port = u16::from_be_bytes([b[1], b[2]]);
        let dev = String::from_utf8_lossy(&b[3..19]).to_string();
        let fp = String::from_utf8_lossy(&b[19..]).to_string();
        if dev == s.me.device_id || !s.members.iter().any(|m| m.id == dev && m.active()) { return; }
        let addr = SocketAddr::new(from.ip(), port);
        self.remember_peer(&dev, addr);
        self.inner.gehoert.lock().unwrap().insert((s.group.sync_id.clone(), from.ip()), Instant::now());
        if b[0] & 2 == 0 {
            let mut g = self.inner.geantwortet.lock().unwrap();
            if g.get(&dev).is_none_or(|t| t.elapsed() > Duration::from_secs(5)) { g.insert(dev.clone(), Instant::now()); drop(g); self.announce(false, Some((&s.group.sync_id, from))); }
        }
        if s.fingerprint.starts_with(&fp) {
            if fp.len() == 16 { self.inner.gleich.lock().unwrap().insert(s.group.sync_id.clone(), (Instant::now(), s.members.iter().find(|m| m.id == dev).map(|m| m.name.clone()).unwrap_or_default())); }
            return;
        }
        let due = {
            let mut la = self.inner.last_auto.lock().unwrap();
            let ok = b[0] & 1 == 1 || la.get(&dev).is_none_or(|t| t.elapsed() >= AUTO_GAP);
            if ok { la.insert(dev.clone(), Instant::now()); }
            ok
        };
        if !due { return; }
        let (a, sid, t0) = (self.clone(), s.group.sync_id.clone(), Instant::now());
        std::thread::spawn(move || {
            let Err((_, e)) = a.sync_client(&sid, addr) else { return };
            // Vielleicht erreicht das andere Gerät uns: erst melden, wenn auch das ausbleibt.
            std::thread::sleep(Duration::from_secs(6));
            if a.inner.erfolg.lock().unwrap().get(&sid).is_some_and(|t| *t >= t0) || a.im_tausch(&sid) { return; }
            if a.getrennt(&sid) { (a.inner.cb)(Event::NichtErreicht { sync_id: sid, getrennt: true, grund: None }); return; }
            (a.inner.cb)(Event::Error(crate::i18n::tf("errSyncWith", &[("addr", &addr.to_string()), ("error", &e)])));
        });
    }
}

/// Hat die Gegenstelle die Verbindung geschlossen? Prüft ohne zu warten und ohne Daten zu verbrauchen.
fn gegenstelle_weg(s: &TcpStream) -> bool {
    if s.set_nonblocking(true).is_err() { return true; }
    let mut b = [0u8; 1];
    let r = s.peek(&mut b);
    let _ = s.set_nonblocking(false);
    match r { Ok(0) => true, Ok(_) => false, Err(e) => e.kind() != std::io::ErrorKind::WouldBlock }
}

fn udp_socket(port: u16) -> std::io::Result<UdpSocket> {
    use socket2::{Domain, Protocol, Socket, Type};
    let s = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    s.set_reuse_address(true)?;
    s.set_broadcast(true)?;
    s.bind(&SocketAddr::from((Ipv4Addr::UNSPECIFIED, port)).into())?;
    Ok(s.into())
}

fn mac(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut m = <Blake2sMac256 as KeyInit>::new_from_slice(key).expect("Schlüssellänge");
    m.update(data);
    m.finalize().into_bytes().to_vec()
}

fn hello(s: &Snapshot, port: u16) -> String {
    serde_json::json!({"sync": s.group.sync_id, "id": s.me.device_id, "name": s.me.name, "fp": s.fingerprint, "port": port, "v": 2,
                       "addrs": local_addrs().iter().map(|(ip, _)| ip.to_string()).collect::<Vec<_>>()}).to_string()
}

fn check_member(snap: &Snapshot, h: &serde_json::Value, remote: &[u8]) -> Result<Member, String> {
    if h["sync"].as_str() != Some(snap.group.sync_id.as_str()) { return Err(crate::i18n::t("errSyncOtherVault")); }
    let id = h["id"].as_str().ok_or_else(|| crate::i18n::t("errSyncDeviceIdMissing"))?;
    let m = snap.members.iter().find(|m| m.id == id).ok_or_else(|| crate::i18n::t("errSyncNotPaired"))?;
    if !m.active() { return Err(crate::i18n::t("errSyncRemoved")); }
    if m.public != remote { return Err(crate::i18n::t("errSyncKeyMismatch")); }
    Ok(m.clone())
}

fn join_transfer(pw: &str, bytes: &[u8]) -> Vec<u8> {
    let mut v = vec![pw.len() as u8];
    v.extend_from_slice(pw.as_bytes());
    v.extend_from_slice(bytes);
    v
}
fn split_transfer(b: &[u8]) -> Result<(String, Vec<u8>), String> {
    let n = *b.first().ok_or_else(|| crate::i18n::t("errSyncEmpty"))? as usize;
    if b.len() < 1 + n { return Err(crate::i18n::t("errSyncIncomplete")); }
    Ok((String::from_utf8_lossy(&b[1..1 + n]).into(), b[1 + n..].to_vec()))
}

// ---- Rahmen und Handschlag ----------------------------------------------------------------

fn write_u32<S: Write>(s: &mut S, n: u32) -> Result<(), String> { s.write_all(&n.to_be_bytes()).map_err(|e| e.to_string()) }
/// Lesefehler verständlich: Ein vorzeitig geschlossener Strom heißt fast immer, dass die Gegenstelle ablehnt.
fn io_text(e: std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::UnexpectedEof { crate::i18n::t("errSyncPeerClosed") } else { e.to_string() }
}

fn read_u32<S: Read>(s: &mut S) -> Result<u32, String> { let mut b = [0u8; 4]; s.read_exact(&mut b).map_err(io_text)?; Ok(u32::from_be_bytes(b)) }
fn write_frame<S: Write>(s: &mut S, b: &[u8]) -> Result<(), String> { write_u32(s, b.len() as u32)?; s.write_all(b).map_err(|e| e.to_string()) }
fn read_frame<S: Read>(s: &mut S, max: usize) -> Result<Vec<u8>, String> {
    let n = read_u32(s)? as usize;
    if n > max { return Err(crate::i18n::t("errMessageTooLarge")); }
    let mut b = vec![0u8; n];
    s.read_exact(&mut b).map_err(io_text)?;
    Ok(b)
}

/// SPAKE2 mit dem Kopplungscode; Ergebnis: 32 Byte für Noise-psk.
fn spake<S: Read + Write>(s: &mut S, code: &str) -> Result<[u8; 32], String> {
    use spake2::{Ed25519Group, Identity as SpId, Password, Spake2};
    let (st, out) = Spake2::<Ed25519Group>::start_symmetric(&Password::new(code.as_bytes()), &SpId::new(b"cardfold-pair-1"));
    write_frame(s, &out)?;
    let inbound = read_frame(s, 256)?;
    let key = st.finish(&inbound).map_err(|e| format!("{e:?}"))?;
    let mut k = [0u8; 32];
    k.copy_from_slice(&Blake2s256::digest(&key));
    Ok(k)
}

fn handshake<S: Read + Write>(s: &mut S, pattern: &str, prologue: &[u8], private: &[u8], psk: Option<&[u8; 32]>, initiator: bool, erwartet: Option<&[Member]>) -> Result<(snow::TransportState, Vec<u8>), String> {
    let mut b = snow::Builder::new(pattern.parse().map_err(|e| format!("{e:?}"))?).local_private_key(private).prologue(prologue);
    if let Some(k) = psk { b = b.psk(3, k); }
    let mut hs = if initiator { b.build_initiator() } else { b.build_responder() }.map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; 65535];
    let mut mine = initiator;
    while !hs.is_handshake_finished() {
        if mine {
            let n = hs.write_message(&[], &mut buf).map_err(|e| e.to_string())?;
            write_frame(s, &buf[..n])?;
        } else {
            let m = read_frame(s, 65535)?;
            hs.read_message(&m, &mut buf).map_err(|e| e.to_string())?;
            // Fremde Gegenstelle (z. B. gleiche Adresse in einem anderen Netz): aufhören, bevor der eigene Schlüssel hinausgeht.
            if let (Some(ms), Some(r)) = (erwartet, hs.get_remote_static()) { if !ms.iter().any(|m| m.public == r && m.active()) { return Err(crate::i18n::t("errSyncNotPaired")); } }
        }
        mine = !mine;
    }
    let remote = hs.get_remote_static().ok_or_else(|| crate::i18n::t("errSyncNoRemoteKey"))?.to_vec();
    Ok((hs.into_transport_mode().map_err(|e| e.to_string())?, remote))
}

fn send<S: Write>(s: &mut S, t: &mut snow::TransportState, data: &[u8]) -> Result<(), String> {
    write_u32(s, data.len() as u32)?;
    let mut buf = vec![0u8; 65535];
    for chunk in data.chunks(65000) {
        let n = t.write_message(chunk, &mut buf).map_err(|e| e.to_string())?;
        write_frame(s, &buf[..n])?;
    }
    s.flush().map_err(|e| e.to_string())
}

fn recv<S: Read>(s: &mut S, t: &mut snow::TransportState) -> Result<Vec<u8>, String> {
    let total = read_u32(s)? as usize;
    if total > MAX_MSG { return Err(crate::i18n::t("errMessageTooLarge")); }
    let mut out = Vec::with_capacity(total);
    let mut buf = vec![0u8; 65535];
    while out.len() < total {
        let m = read_frame(s, 65535)?;
        let n = t.read_message(&m, &mut buf).map_err(|e| e.to_string())?;
        out.extend_from_slice(&buf[..n]);
    }
    Ok(out)
}

#[cfg(test)]
mod netz_tests {
    use super::*;

    /// Keine 169.254-Adresse neben einer echten Heimnetzadresse.
    #[test]
    fn eigene_adressen_und_netzprofil() {
        let a = local_addrs();
        if a.iter().any(|(ip, _)| !ip.is_link_local()) { assert!(a.iter().all(|(ip, _)| !ip.is_link_local()), "{a:?}"); }
        println!("Adressen: {a:?}");
    }

    #[test]
    fn nur_eigene_netze() {
        for (a, ja) in [("10.13.41.62", true), ("192.168.1.2", true), ("100.64.3.4", true), ("100.128.0.1", false), ("8.8.8.8", false), ("172.32.0.1", false)] { assert_eq!(is_private(a.parse().unwrap()), ja, "{a}"); }
    }

    /// Mitleser im offenen WLAN: weder Kennung noch Geräte noch Stand stehen im Klartext, und zwei Rufe sind nicht vergleichbar.
    #[test]
    fn rufe_und_koepfe_verborgen() {
        let (g, fremd) = (Group::generate(), Group::generate());
        let inhalt = b"\x01\xba\xcd0123456789abcdefFINGERABDRUCK123";
        let (a, b) = (ruf_zu(&g.secret, inhalt), ruf_zu(&g.secret, inhalt));
        assert_ne!(a, b);
        assert!(!a.windows(8).any(|w| inhalt.windows(8).any(|x| x == w)));
        assert_eq!(ruf_auf(&g.secret, &a).as_deref(), Some(&inhalt[..]));
        assert!(ruf_auf(&fremd.secret, &a).is_none());
        let mut kaputt = a.clone();
        *kaputt.last_mut().unwrap() ^= 1;
        assert!(ruf_auf(&g.secret, &kaputt).is_none() && ruf_auf(&g.secret, &a[..20]).is_none());
        let (k, l) = (kopf_kennung(&g), kopf_kennung(&g));
        assert!(k != l && !k.contains(&g.sync_id) && k.len() < 256);
        assert!(kopf_passt(&k, &g.sync_id, &g.secret) && kopf_passt(&g.sync_id, &g.sync_id, &g.secret));
        assert!(!kopf_passt(&k, &fremd.sync_id, &fremd.secret) && !kopf_passt("~", &g.sync_id, &g.secret) && !kopf_passt("~zzüü", &g.sync_id, &g.secret));
    }

    fn geraet(tx: mpsc::Sender<Event>) -> Engine { Engine::start(IpAddr::V4(Ipv4Addr::LOCALHOST), 0, 0, move |e| { let _ = tx.send(e); }).unwrap() }
    fn stand(g: &Group, me: &Identity, ms: &[Member], fp: &str) -> Snapshot {
        Snapshot { group: g.clone(), me: me.clone(), members: ms.to_vec(), vault_name: "Muster".into(), fingerprint: fp.into(), transfer: Arc::new((format!("Tresor {fp}").into_bytes(), "pw".into())) }
    }

    /// Abgleich in beide Richtungen mit verborgener Kennung, auch mit einer älteren Gegenstelle (legt zuerst auf).
    #[test]
    fn abgleich_neu_und_alt() {
        let g = Group::generate();
        let (a, b) = (Identity::generate("Laptop", "a"), Identity::generate("Handy", "b"));
        let ms = [a.as_member(), b.as_member()];
        let ((ta, ra), (tb, rb)) = (mpsc::channel(), mpsc::channel());
        let (ea, eb) = (geraet(ta), geraet(tb));
        ea.set_vault(stand(&g, &a, &ms, "1111111111111111"));
        eb.set_vault(stand(&g, &b, &ms, "2222222222222222"));
        let lo = |p| SocketAddr::from((Ipv4Addr::LOCALHOST, p));
        ea.sync_client(&g.sync_id, lo(eb.port())).unwrap();
        let da = |rx: &mpsc::Receiver<Event>| super::chip_tests::warte(rx, 5, |e| if let Event::Received { bytes, .. } = e { Some(String::from_utf8(bytes).unwrap()) } else { None });
        assert_eq!((da(&ra).as_deref(), da(&rb).as_deref()), (Some("Tresor 2222222222222222"), Some("Tresor 1111111111111111")));
        assert_eq!(ea.inner.alt.lock().unwrap().get(&lo(eb.port())), Some(&false));
        // Vorgeschaltete „ältere Fassung“: legt bei verborgener Kennung auf, reicht einfache Kennungen durch
        let alt = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let (an, ziel) = (alt.local_addr().unwrap(), lo(eb.port()));
        std::thread::spawn(move || for s in alt.incoming().flatten() {
            let mut s = s;
            let mut k = [0u8; 3];
            s.read_exact(&mut k).unwrap();
            if k[2] == b'~' { continue; }
            let mut z = TcpStream::connect(ziel).unwrap();
            z.write_all(&k).unwrap();
            let (mut s2, mut z2) = (s.try_clone().unwrap(), z.try_clone().unwrap());
            std::thread::spawn(move || { let _ = std::io::copy(&mut z2, &mut s2); let _ = s2.shutdown(std::net::Shutdown::Both); });
            std::thread::spawn(move || { let _ = std::io::copy(&mut s, &mut z); });
        });
        ea.sync_client(&g.sync_id, an).unwrap();
    }

    /// Anruf an eine Adresse, die inzwischen einem fremden Gerät gehört: der eigene Schlüssel geht nicht hinaus.
    #[test]
    fn fremder_bekommt_keinen_schluessel() {
        let g = Group::generate();
        let (a, b, x) = (Identity::generate("Laptop", "a"), Identity::generate("Handy", "b"), Identity::generate("Fremd", "x"));
        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let an = l.local_addr().unwrap();
        let f = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut n = [0u8; 2];
            s.read_exact(&mut n).unwrap();
            s.read_exact(&mut vec![0u8; n[1] as usize]).unwrap();
            handshake(&mut s, NOISE_SYNC, PROLOGUE_SYNC, &x.private, None, false, None).map(|(_, r)| r)
        });
        let e = geraet(mpsc::channel().0);
        e.set_vault(stand(&g, &a, &[a.as_member(), b.as_member()], "1111111111111111"));
        assert!(e.sync_client(&g.sync_id, an).is_err());
        assert!(f.join().unwrap().is_err(), "Fremdes Gerät hat den Geräteschlüssel bekommen");
    }

    /// Koppeln, obwohl das neue Gerät den Gastgeber nicht erreicht: der Gastgeber ruft zurück. Falscher Code scheitert.
    #[test]
    fn koppeln_per_rueckruf() {
        for richtig in [true, false] {
            let g = Group::generate();
            let a = Identity::generate("Laptop", "a");
            let ((ta, ra), (tb, rb)) = (mpsc::channel(), mpsc::channel());
            let (ea, eb) = (geraet(ta), geraet(tb));
            ea.set_vault(stand(&g, &a, &[a.as_member()], "1111111111111111"));
            ea.offer_pairing(&g.sync_id, "1234 5678");
            let ziel = SocketAddr::from((Ipv4Addr::LOCALHOST, eb.port()));
            ea.rueckruf(ziel); // noch kein Beitritt: nichts geschieht
            assert!(ea.pairing_open() && ra.try_recv().is_err());
            eb.join(vec![], if richtig { "12345678" } else { "87654321" }, "Handy", "b");
            ea.rueckruf(ziel);
            let neu = super::chip_tests::warte(&rb, if richtig { 5 } else { 1 }, |e| if let Event::Joined { group, bytes, .. } = e { Some((group.sync_id, bytes)) } else { None });
            if richtig {
                assert_eq!(neu, Some((g.sync_id.clone(), b"Tresor 1111111111111111".to_vec())));
                assert!(super::chip_tests::warte(&ra, 5, |e| matches!(e, Event::PairedHost { .. }).then_some(())).is_some());
            } else {
                // Der Tippfehler wird sofort gemeldet, nicht erst nach einer Minute Warten.
                assert!(neu.is_none() && ea.pairing_open());
                assert!(eb.inner.beitritt.lock().unwrap().is_none());
            }
            eb.cancel_pairing();
        }
    }

    /// Ein abgelaufener Kopplungscode verbindet niemanden mehr, auch wenn er stimmt; die Anzeige holt dann einen neuen.
    #[test]
    fn abgelaufener_code_gilt_nicht() {
        let g = Group::generate();
        let a = Identity::generate("Laptop", "a");
        let ((ta, _ra), (tb, rb)) = (mpsc::channel(), mpsc::channel());
        let (ea, eb) = (geraet(ta), geraet(tb));
        ea.set_vault(stand(&g, &a, &[a.as_member()], "1111111111111111"));
        ea.offer_pairing(&g.sync_id, "1234 5678");
        assert!(!ea.pairing_abgelaufen());
        ea.inner.offer.lock().unwrap().as_mut().unwrap().until = Instant::now();
        assert!(ea.pairing_abgelaufen());
        let beitreten = |code: &str| {
            eb.join(vec![], code, "Handy", "b");
            ea.rueckruf(SocketAddr::from((Ipv4Addr::LOCALHOST, eb.port())));
            let da = super::chip_tests::warte(&rb, 2, |e| matches!(e, Event::Joined { .. }).then_some(())).is_some();
            eb.cancel_pairing();
            da
        };
        assert!(!beitreten("12345678"), "abgelaufener Code koppelt noch");
        ea.offer_pairing(&g.sync_id, "2222 3333");
        assert!(!ea.pairing_abgelaufen() && beitreten("22223333"), "neuer Code koppelt nicht");
    }

    /// Ruft im offenen Netz ein fremder Gastgeber zurück, wartet der Beitritt weiter auf den gewählten.
    #[test]
    fn fremder_gastgeber_bricht_beitritt_nicht_ab() {
        let g = Group::generate();
        let a = Identity::generate("Fremd", "a");
        let ((ta, _ra), (tb, rb)) = (mpsc::channel(), mpsc::channel());
        let (ea, eb) = (geraet(ta), geraet(tb));
        ea.set_vault(stand(&g, &a, &[a.as_member()], "1111111111111111"));
        ea.offer_pairing(&g.sync_id, "1111 1111");
        let ich = Identity::generate("Handy", "b");
        *eb.inner.beitritt.lock().unwrap() = Some(Beitritt { code: "22222222".into(), me: ich, bis: Instant::now() + Duration::from_secs(30), ziele: vec![[10, 0, 0, 9].into()], abgewiesen: HashSet::new() });
        // 127.0.0.1 steht sonst für das USB-Kabel; hier zählt nur die Ablehnung eines schon abgewiesenen Anrufers.
        eb.inner.beitritt.lock().unwrap().as_mut().unwrap().abgewiesen.insert(Ipv4Addr::LOCALHOST.into());
        ea.rueckruf(SocketAddr::from((Ipv4Addr::LOCALHOST, eb.port())));
        std::thread::sleep(Duration::from_millis(300));
        assert!(eb.inner.beitritt.lock().unwrap().is_some() && rb.try_recv().is_err());
        assert_eq!(ea.inner.offer.lock().unwrap().as_ref().unwrap().failures, 0);
    }

    /// „Dieses WLAN trennt die Geräte“ nur, wenn ein Gerät dieses Tresors zu hören ist, aber auf keinen Anruf antwortet.
    #[test]
    fn getrennt_nur_mit_beleg() {
        let e = geraet(mpsc::channel().0);
        let ip: IpAddr = [192, 168, 7, 9].into();
        e.inner.gehoert.lock().unwrap().insert(("eins".into(), ip), Instant::now());
        assert!(!e.getrennt("eins"));
        e.inner.stumm.lock().unwrap().insert(ip, Instant::now());
        assert!(e.getrennt("eins") && !e.getrennt("zwei"));
    }

    /// Beide Geräte auf demselben Stand, Verbindung unmöglich: „abgeglichen“, nicht „kein Gerät erreichbar“.
    #[test]
    fn gleicher_stand_ohne_verbindung() {
        let g = Group::generate();
        let (a, b) = (Identity::generate("Laptop", "a"), Identity::generate("Handy", "b"));
        let (ta, ra) = mpsc::channel();
        let ea = geraet(ta);
        let s = stand(&g, &a, &[a.as_member(), b.as_member()], "1111111111111111");
        ea.set_vault(s.clone());
        ea.sync_now(&g.sync_id);
        let ruf = [&[0u8, 0, 1][..], b.device_id.as_bytes(), b"1111111111111111"].concat();
        ea.ruf_gehoert(&s, &ruf, SocketAddr::from(([10, 255, 255, 1], 9)));
        let r = super::chip_tests::warte(&ra, 15, |e| match e { Event::Done { exchanged, from_name, .. } => Some((exchanged, from_name)), Event::NichtErreicht { .. } => Some((true, "nicht erreicht".into())), _ => None });
        assert_eq!(r, Some((false, "Handy".into())));
    }

    /// Gemerkte Adressen überstehen einen Neustart und bleiben auf das eigene Netz und sechs Stück begrenzt.
    #[test]
    fn adressen_merken() {
        let d = std::env::temp_dir().join(format!("cardfold-orte-{}.json", hex(&random::<6>())));
        let e = geraet(mpsc::channel().0);
        e.set_merker(d.clone());
        for i in 1..10u8 { e.remember_peer("geraet", SocketAddr::from(([192, 168, 7, i], TCP_PORT))); }
        e.remember_peer("geraet", SocketAddr::from(([8, 8, 8, 8], TCP_PORT)));
        let n = geraet(mpsc::channel().0);
        n.set_merker(d.clone());
        let l = n.inner.orte.lock().unwrap()["geraet"].clone();
        assert_eq!((l.len(), l[0]), (6, SocketAddr::from(([192, 168, 7, 9], TCP_PORT))));
        let _ = std::fs::remove_file(d);
    }
}

#[cfg(test)]
pub mod chip_tests {
    //! Chip-Anfrage über das Netz: Kodierung, Ablauf zwischen zwei Diensten auf 127.0.0.1, Zeitlimit,
    //! Abbruch, gesperrtes Handy und Ablehnung nicht gekoppelter Geräte. Nur Musterdaten (ICAO/BSI).
    use super::*;

    const LO: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

    pub fn muster_anfrage() -> ChipAnfrage {
        ChipAnfrage::neu("passport", ["C01X00T47".into(), "640812".into(), "270228".into(), String::new()])
    }

    /// Zwei Geräte derselben Gruppe: PC und Handy (oder ein fremdes Gerät mit eigener, nicht gekoppelter Identität).
    pub struct Paar { pub pc: Engine, pub handy: Engine, pub ev_pc: mpsc::Receiver<Event>, pub ev_handy: mpsc::Receiver<Event>, pub sid: String, pub handy_id: String }

    fn snapshot(g: &Group, me: &Identity, members: &[Member]) -> Snapshot {
        Snapshot { group: g.clone(), me: me.clone(), members: members.to_vec(), vault_name: "Muster".into(), fingerprint: "fp".into(), transfer: Arc::new((vec![], String::new())) }
    }

    /// `gekoppelt = false`: das Handy kennt den PC nicht (eigene Identität des PCs fehlt in seiner Geräteliste).
    pub fn paar(gekoppelt: bool) -> Paar {
        let g = Group::generate();
        let pc = Identity::generate("Laptop", "a");
        let handy = Identity::generate("Handy", "b");
        let mut m_handy = handy.as_member();
        m_handy.kind = "phone".into();
        let mut m_pc = pc.as_member();
        m_pc.kind = "pc".into();
        let alle = vec![m_pc.clone(), m_handy.clone()];
        let (tp, ev_pc) = mpsc::channel();
        let (th, ev_handy) = mpsc::channel();
        let e_pc = Engine::start(LO, 0, 0, move |e| { let _ = tp.send(e); }).unwrap();
        let e_handy = Engine::start(LO, 0, 0, move |e| { let _ = th.send(e); }).unwrap();
        e_pc.set_vault(snapshot(&g, &pc, &alle));
        e_handy.set_vault(snapshot(&g, &handy, if gekoppelt { &alle[..] } else { std::slice::from_ref(&m_handy) }));
        e_handy.set_chip_reader(true);
        e_pc.remember_peer(&handy.device_id, SocketAddr::new(LO, e_handy.port()));
        Paar { pc: e_pc, handy: e_handy, ev_pc, ev_handy, sid: g.sync_id, handy_id: handy.device_id }
    }

    pub fn warte<T>(rx: &mpsc::Receiver<Event>, secs: u64, f: impl Fn(Event) -> Option<T>) -> Option<T> {
        let ende = Instant::now() + Duration::from_secs(secs);
        while let Some(rest) = ende.checked_duration_since(Instant::now()) {
            match rx.recv_timeout(rest) { Ok(e) => if let Some(x) = f(e) { return Some(x); }, Err(_) => return None }
        }
        None
    }

    pub fn ergebnis(rx: &mpsc::Receiver<Event>, secs: u64) -> Option<Result<String, ChipAbsage>> {
        warte(rx, secs, |e| if let Event::ChipErgebnis { ergebnis, .. } = e { Some(ergebnis) } else { None })
    }

    #[test]
    fn anfrage_kodierung() {
        let a = muster_anfrage();
        assert_eq!(a.id.len(), 16);
        let b = ChipAnfrage::from_json(a.to_json().as_bytes()).unwrap();
        assert_eq!(a, b);
        assert_eq!(b.zugang().as_deref(), Some("C01X00T47|640812|270228"));
        // nur CAN
        let c = ChipAnfrage::neu("identity_card", [String::new(), String::new(), String::new(), "123456".into()]);
        assert_eq!(ChipAnfrage::from_json(c.to_json().as_bytes()).unwrap().zugang().as_deref(), Some("CAN|123456"));
        // MRZ hat Vorrang vor der CAN
        let d = ChipAnfrage::neu("identity_card", ["T22000129".into(), "640812".into(), "310201".into(), "123456".into()]);
        assert_eq!(d.zugang().as_deref(), Some("T22000129|640812|310201"));
        // ungültig: keine Zugangsdaten, kaputte Daten, fremde Art, neuere Version, Frist zu lang, Kennung
        let schlecht = |f: &dyn Fn(&mut serde_json::Value)| { let mut v: serde_json::Value = serde_json::from_str(&a.to_json()).unwrap(); f(&mut v); ChipAnfrage::from_json(v.to_string().as_bytes()).is_err() };
        assert!(schlecht(&|v| { v["nummer"] = "".into(); }));
        assert!(schlecht(&|v| { v["geburt"] = "64081".into(); }));
        assert!(schlecht(&|v| { v["nummer"] = "c01x<00".into(); }));
        assert!(schlecht(&|v| { v["can"] = "12".into(); }));
        assert!(schlecht(&|v| { v["typ"] = "chip-antwort".into(); }));
        assert!(schlecht(&|v| { v["v"] = 2.into(); }));
        assert!(schlecht(&|v| { v["frist"] = 600.into(); }));
        assert!(schlecht(&|v| { v["id"] = "a b".into(); }));
        assert!(ChipAnfrage::from_json(b"kein JSON").is_err());
    }

    #[test]
    fn nachrichten_kodierung() {
        let daten = r#"{"mrz":["P<D<<MUSTERMANN<<ERIKA"],"foto":"AQI=","art":"jpeg","fotoFehler":""}"#;
        for a in [ChipAntwort::Angenommen, ChipAntwort::Daten(daten.into()), ChipAntwort::Absage(ChipAbsage::neu(grund::CHIP, "chipErrAccess"))] {
            let (id, b) = chip_nachricht_lesen(chip_nachricht("abc", &a).as_bytes()).unwrap();
            assert_eq!(id, "abc");
            match (&a, &b) {
                (ChipAntwort::Daten(x), ChipAntwort::Daten(y)) => assert_eq!(serde_json::from_str::<serde_json::Value>(x).unwrap(), serde_json::from_str::<serde_json::Value>(y).unwrap()),
                _ => assert_eq!(a, b),
            }
        }
        // kaputtes Chip-JSON wird zur Absage, nicht zum Absturz
        let (_, b) = chip_nachricht_lesen(chip_nachricht("x", &ChipAntwort::Daten("kaputt".into())).as_bytes()).unwrap();
        assert_eq!(b, ChipAntwort::Absage(ChipAbsage::neu(grund::CHIP, "chipErrData")));
        // unbekannte Art, neuere Version, fehlende Kennung
        assert!(chip_nachricht_lesen(br#"{"typ":"chip-neu","v":1,"id":"x"}"#).is_err());
        assert!(chip_nachricht_lesen(br#"{"typ":"chip-angenommen","v":9,"id":"x"}"#).is_err());
        assert!(chip_nachricht_lesen(br#"{"typ":"chip-angenommen","v":1}"#).is_err());
    }

    /// Ganzer Weg: Anfrage, Annahme am Handy, Daten zurück.
    #[test]
    fn anfrage_ueber_netz() {
        let p = paar(true);
        let a = muster_anfrage();
        p.pc.chip_anfragen(&p.sid, a.clone());
        let (von, erhalten) = warte(&p.ev_handy, 10, |e| if let Event::ChipGefragt { von, anfrage, .. } = e { Some((von, anfrage)) } else { None }).expect("Handy bekam keine Anfrage");
        assert_eq!((von.as_str(), &erhalten), ("Laptop", &a));
        assert_eq!(p.handy.chip_offen().as_deref(), Some(a.id.as_str()));
        assert!(p.handy.chip_antworten(&a.id, ChipAntwort::Angenommen));
        assert!(warte(&p.ev_pc, 10, |e| matches!(e, Event::ChipAngenommen { .. }).then_some(())).is_some(), "keine Annahme am PC");
        let daten = r#"{"mrz":["P<D<<MUSTERMANN<<ERIKA<<<<<<<<<<<<<<<<<<<<<<","C01X00T478D<<6408125F2702283<<<<<<<<<<<<<<<4"],"foto":"","art":"","fotoFehler":""}"#;
        assert!(p.handy.chip_antworten(&a.id, ChipAntwort::Daten(daten.into())));
        let r = ergebnis(&p.ev_pc, 10).expect("kein Ergebnis").expect("Absage statt Daten");
        assert_eq!(serde_json::from_str::<serde_json::Value>(&r).unwrap(), serde_json::from_str::<serde_json::Value>(daten).unwrap());
        // danach ist nichts mehr offen; eine zweite Antwort geht ins Leere
        std::thread::sleep(Duration::from_millis(300));
        assert!(p.handy.chip_offen().is_none());
        assert!(!p.handy.chip_antworten(&a.id, ChipAntwort::Angenommen));
    }

    #[test]
    fn ablehnen_am_handy() {
        let p = paar(true);
        let a = muster_anfrage();
        p.pc.chip_anfragen(&p.sid, a.clone());
        warte(&p.ev_handy, 10, |e| matches!(e, Event::ChipGefragt { .. }).then_some(())).expect("keine Anfrage");
        p.handy.chip_antworten(&a.id, ChipAntwort::Absage(ChipAbsage::neu(grund::ABGELEHNT, "")));
        assert_eq!(ergebnis(&p.ev_pc, 10).unwrap().unwrap_err().grund, grund::ABGELEHNT);
    }

    /// Zeitlimit (hier 1 s): das Handy sagt selbst ab und meldet das Ende.
    #[test]
    fn zeitlimit() {
        let p = paar(true);
        let mut a = muster_anfrage();
        a.frist = 1;
        let t0 = Instant::now();
        p.pc.chip_anfragen(&p.sid, a);
        assert_eq!(ergebnis(&p.ev_pc, 10).unwrap().unwrap_err().grund, grund::ZEITLIMIT);
        assert!(t0.elapsed() < Duration::from_secs(5), "{:?}", t0.elapsed());
        assert_eq!(warte(&p.ev_handy, 5, |e| if let Event::ChipEnde { grund, .. } = e { Some(grund) } else { None }).as_deref(), Some(grund::ZEITLIMIT));
    }

    /// Abbrechen am PC: Verbindung zu, das Handy merkt es.
    #[test]
    fn abbruch_am_pc() {
        let p = paar(true);
        let a = muster_anfrage();
        p.pc.chip_anfragen(&p.sid, a.clone());
        warte(&p.ev_handy, 10, |e| matches!(e, Event::ChipGefragt { .. }).then_some(())).expect("keine Anfrage");
        p.pc.chip_abbrechen(&a.id);
        assert_eq!(warte(&p.ev_handy, 5, |e| if let Event::ChipEnde { grund, .. } = e { Some(grund) } else { None }).as_deref(), Some(grund::ABBRUCH));
        assert_eq!(ergebnis(&p.ev_pc, 10).unwrap().unwrap_err().grund, grund::ABBRUCH);
    }

    /// Nicht gekoppeltes Gerät: das Handy bricht nach dem Gruß ab und zeigt nichts an.
    #[test]
    fn ungekoppelt_abgelehnt() {
        let p = paar(false);
        p.pc.chip_anfragen(&p.sid, muster_anfrage());
        let r = ergebnis(&p.ev_pc, 10).expect("kein Ergebnis");
        assert!(r.is_err(), "{r:?}");
        assert!(warte(&p.ev_handy, 1, |e| matches!(e, Event::ChipGefragt { .. }).then_some(())).is_none(), "Anfrage eines fremden Geräts angenommen");
        assert!(p.handy.chip_offen().is_none());
    }

    /// Gesperrtes Handy, Handy ohne Chipleser, andere Gruppe, kein Handy gekoppelt, Handy nicht erreichbar.
    #[test]
    fn absagen_vor_der_verbindung() {
        let p = paar(true);
        p.handy.clear();
        p.pc.chip_anfragen(&p.sid, muster_anfrage());
        assert_eq!(ergebnis(&p.ev_pc, 10).unwrap().unwrap_err().grund, grund::GESPERRT);

        let p = paar(true);
        p.handy.set_chip_reader(false);
        p.pc.chip_anfragen(&p.sid, muster_anfrage());
        assert_eq!(ergebnis(&p.ev_pc, 10).unwrap().unwrap_err().grund, grund::KEIN_LESER);

        let p = paar(true);
        p.handy.remove_vault(&p.sid);
        p.pc.chip_anfragen(&p.sid, muster_anfrage());
        assert_eq!(ergebnis(&p.ev_pc, 10).unwrap().unwrap_err().grund, grund::TRESOR_ZU);

        // ein altes Cardfold kennt „C“ nicht: Verbindung zu, kein Absturz
        let p = paar(true);
        let alt = TcpListener::bind((LO, 0)).unwrap();
        p.pc.remember_peer(&p.handy_id, alt.local_addr().unwrap());
        std::thread::spawn(move || { if let Ok((mut s, _)) = alt.accept() { let mut b = [0u8; 1]; let _ = s.read_exact(&mut b); } });
        p.pc.chip_anfragen(&p.sid, muster_anfrage());
        assert_eq!(ergebnis(&p.ev_pc, 10).unwrap().unwrap_err().grund, grund::VERALTET);

        // Gruppe ohne Handy
        let g = Group::generate();
        let me = Identity::generate("Laptop", "a");
        let (tx, rx) = mpsc::channel();
        let e = Engine::start(LO, 0, 0, move |e| { let _ = tx.send(e); }).unwrap();
        e.set_vault(snapshot(&g, &me, &[me.as_member()]));
        e.chip_anfragen(&g.sync_id, muster_anfrage());
        assert_eq!(ergebnis(&rx, 5).unwrap().unwrap_err().grund, grund::KEIN_HANDY);
    }

    /// Zweite Anfrage, während eine offen ist: „besetzt“.
    #[test]
    fn nur_eine_anfrage_zugleich() {
        let p = paar(true);
        let a = muster_anfrage();
        p.pc.chip_anfragen(&p.sid, a.clone());
        warte(&p.ev_handy, 10, |e| matches!(e, Event::ChipGefragt { .. }).then_some(())).expect("keine Anfrage");
        p.pc.chip_anfragen(&p.sid, muster_anfrage());
        assert_eq!(ergebnis(&p.ev_pc, 10).unwrap().unwrap_err().grund, grund::BESETZT);
        p.handy.chip_antworten(&a.id, ChipAntwort::Absage(ChipAbsage::neu(grund::ABGELEHNT, "")));
        assert_eq!(ergebnis(&p.ev_pc, 10).unwrap().unwrap_err().grund, grund::ABGELEHNT);
    }
}
