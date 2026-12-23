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
//! - Finden: UDP-Rundruf mit Prüfsumme über das gemeinsame Gruppengeheimnis.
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
const PROLOGUE_CHIP: &[u8] = b"cardfold-chip-1";
const MAX_MSG: usize = 64 * 1024 * 1024;
const AUTO_GAP: Duration = Duration::from_secs(20);
const PAIR_TIME: Duration = Duration::from_secs(300);

fn b64(b: &[u8]) -> String { base64::engine::general_purpose::STANDARD.encode(b) }
fn unb64(s: &str) -> Vec<u8> { base64::engine::general_purpose::STANDARD.decode(s).unwrap_or_default() }
fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }
fn now_s() -> i64 { chrono::Utc::now().timestamp() }
fn random<const N: usize>() -> [u8; N] { let mut b = [0u8; N]; getrandom::fill(&mut b).expect("Zufall"); b }

pub fn this_kind() -> &'static str { if cfg!(target_os = "android") { "phone" } else { "pc" } }

pub fn digest_hex(b: &[u8]) -> String { hex(&Blake2s256::digest(b)) }

/// Nur Adressen im eigenen Netz (und Loopback für Tests).
pub fn is_private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => a.is_private() || a.is_link_local() || a.is_loopback(),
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

/// Windows: Ist der PC gerade in einem Netz, das Windows als „öffentlich“ einstuft? Dort lässt die
/// Firewall-Regel des Installers (nur private Netze) das Handy nicht herein.
#[cfg(windows)]
pub fn public_network() -> bool {
    use windows::Win32::Networking::NetworkListManager::{INetworkListManager, NetworkListManager, NLM_ENUM_NETWORK_CONNECTED, NLM_NETWORK_CATEGORY_PUBLIC};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_APARTMENTTHREADED};
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let Ok(nlm) = CoCreateInstance::<_, INetworkListManager>(&NetworkListManager, None, CLSCTX_ALL) else { return false };
        let Ok(nets) = nlm.GetNetworks(NLM_ENUM_NETWORK_CONNECTED) else { return false };
        loop {
            let mut one = [None];
            let mut n = 0u32;
            if nets.Next(&mut one, Some(&mut n)).is_err() || n == 0 { return false; }
            if let Some(net) = one[0].take() {
                if net.GetCategory().is_ok_and(|c| c == NLM_NETWORK_CATEGORY_PUBLIC) { return true; }
            }
        }
    }
}
#[cfg(not(windows))]
pub fn public_network() -> bool { false }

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
    /// Handy: ein gekoppelter PC möchte einen Ausweis-Chip lesen lassen; Antwort mit [`Engine::chip_antworten`].
    ChipGefragt { sync_id: String, von: String, anfrage: ChipAnfrage },
    /// Handy: die offene Chip-Anfrage endete ohne Schlussantwort von hier (PC hat abgebrochen, Zeitlimit).
    ChipEnde { id: String, grund: String },
    /// PC: das Handy hat die eigene Anfrage angenommen und liest jetzt.
    ChipAngenommen { id: String, handy: String },
    /// PC: Ergebnis der eigenen Anfrage (JSON des Chips wie `pass_chip::ergebnis_json`) oder Absage.
    ChipErgebnis { id: String, handy: String, ergebnis: Result<String, ChipAbsage> },
}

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
    udp: Option<UdpSocket>,
    cb: Box<dyn Fn(Event) + Send + Sync>,
    /// Dieses Gerät nimmt Chip-Anfragen an (Handy mit NFC).
    chip_leser: AtomicBool,
    /// Gruppen, deren Tresor hier geöffnet war und jetzt gesperrt ist (Absagegrund „gesperrt“).
    gesperrt: Mutex<HashSet<String>>,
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
        let listener = TcpListener::bind((bind, tcp_port)).or_else(|_| TcpListener::bind((bind, 0)))?;
        let tcp_port = listener.local_addr()?.port();
        let udp = if udp_port == 0 { None } else { udp_socket(udp_port).ok() };
        let inner = Arc::new(Inner {
            vaults: Mutex::new(HashMap::new()), peers: Mutex::new(HashMap::new()), busy: Mutex::new(HashSet::new()), last_auto: Mutex::new(HashMap::new()),
            offer: Mutex::new(None), announce_now: Mutex::new(false), tcp_port, udp_port, udp, cb: Box::new(cb),
            chip_leser: AtomicBool::new(false), gesperrt: Mutex::new(HashSet::new()), chip_offen: Mutex::new(None), chip_laeufe: Mutex::new(HashMap::new()),
        });
        let e = Engine { inner };
        let a = e.clone();
        std::thread::Builder::new().name("abgleich-tcp".into()).spawn(move || {
            for s in listener.incoming().flatten() {
                let a = a.clone();
                std::thread::spawn(move || a.serve(s));
            }
        })?;
        if e.inner.udp.is_some() {
            let a = e.clone();
            std::thread::Builder::new().name("abgleich-udp".into()).spawn(move || a.udp_loop())?;
            let a = e.clone();
            std::thread::Builder::new().name("abgleich-ruf".into()).spawn(move || a.announce_loop())?;
        }
        Ok(e)
    }

    pub fn port(&self) -> u16 { self.inner.tcp_port }

    pub fn set_vault(&self, s: Snapshot) {
        self.inner.gesperrt.lock().unwrap().remove(&s.group.sync_id);
        self.inner.vaults.lock().unwrap().insert(s.group.sync_id.clone(), s);
        *self.inner.announce_now.lock().unwrap() = true;
    }
    pub fn remove_vault(&self, sync_id: &str) { self.inner.vaults.lock().unwrap().remove(sync_id); }
    /// Sperren: alle Tresore aus dem Netzdienst nehmen; eine offene Chip-Anfrage wird mit „gesperrt“ beantwortet.
    pub fn clear(&self) {
        let ids: Vec<String> = self.inner.vaults.lock().unwrap().drain().map(|(k, _)| k).collect();
        self.inner.gesperrt.lock().unwrap().extend(ids);
        *self.inner.offer.lock().unwrap() = None;
        if let Some((_, tx)) = self.inner.chip_offen.lock().unwrap().as_ref() { let _ = tx.send(ChipAntwort::Absage(ChipAbsage::neu(grund::GESPERRT, ""))); }
    }

    pub fn peer_addr(&self, device_id: &str) -> Option<SocketAddr> { self.inner.peers.lock().unwrap().get(device_id).copied() }
    pub fn remember_peer(&self, device_id: &str, addr: SocketAddr) { if is_private(addr.ip()) { self.inner.peers.lock().unwrap().insert(device_id.into(), addr); } }

    /// Sofort mit allen bekannten Geräten abgleichen und im Netz rufen.
    pub fn sync_now(&self, sync_id: &str) {
        let Some(s) = self.inner.vaults.lock().unwrap().get(sync_id).cloned() else { return };
        for m in s.members.iter().filter(|m| m.id != s.me.device_id && m.active()) {
            if let Some(a) = self.peer_addr(&m.id) { self.spawn_sync(sync_id, a); }
        }
        self.announce(true);
    }

    pub fn sync_with(&self, sync_id: &str, addr: SocketAddr) { self.spawn_sync(sync_id, addr); }

    // ---- Kopplung ----

    pub fn offer_pairing(&self, sync_id: &str, code: &str) {
        *self.inner.offer.lock().unwrap() = Some(PairOffer { sync_id: sync_id.into(), code: norm_code(code), until: Instant::now() + PAIR_TIME, failures: 0 });
        *self.inner.announce_now.lock().unwrap() = true;
    }
    pub fn cancel_pairing(&self) { *self.inner.offer.lock().unwrap() = None; }
    pub fn pairing_open(&self) -> bool { self.inner.offer.lock().unwrap().as_ref().is_some_and(|o| o.until > Instant::now()) }

    /// Neues Gerät koppelt sich mit einem Gastgeber (Adressen aus QR-Code oder Rundruf).
    pub fn join(&self, addrs: Vec<SocketAddr>, code: &str, my_name: &str, install_id: &str) {
        self.join_as(addrs, code, Identity::generate(my_name, install_id));
    }

    /// Koppeln mit vorhandenem Geräteschlüssel (Gerät ist für diesen Tresor schon eingerichtet).
    pub fn join_as(&self, addrs: Vec<SocketAddr>, code: &str, me: Identity) {
        let a = self.clone();
        let code = norm_code(code);
        std::thread::spawn(move || {
            let mut last = crate::i18n::t("errSyncNoDevice");
            for addr in addrs {
                if !is_private(addr.ip()) { last = crate::i18n::tf("errSyncNotLocal", &[("addr", &addr.to_string())]); continue; }
                match a.join_one(addr, &code, me.clone()) {
                    Ok(ev) => { (a.inner.cb)(ev); return; }
                    Err(e) => last = e,
                }
            }
            (a.inner.cb)(Event::PairFailed(last));
        });
    }

    fn join_one(&self, addr: SocketAddr, code: &str, me: Identity) -> Result<Event, String> {
        let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(4)).map_err(|e| format!("{addr}: {e}"))?;
        s.set_read_timeout(Some(Duration::from_secs(30))).ok();
        s.write_all(b"P").map_err(|e| e.to_string())?;
        let psk = spake(&mut s, code)?;
        let mut t = handshake(&mut s, NOISE_PAIR, PROLOGUE_PAIR, &me.private, Some(&psk), true).map_err(|_| crate::i18n::t("errSyncCodeWrong"))?.0;
        send(&mut s, &mut t, serde_json::json!({"id": me.device_id, "name": me.name, "kind": this_kind()}).to_string().as_bytes())?;
        let head: serde_json::Value = serde_json::from_slice(&recv(&mut s, &mut t)?).map_err(|e| e.to_string())?;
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
            if let Err(e) = a.sync_client(&sid, addr) { (a.inner.cb)(Event::Error(crate::i18n::tf("errSyncWith", &[("addr", &addr.to_string()), ("error", &e.to_string())]))); }
        });
    }

    fn sync_client(&self, sync_id: &str, addr: SocketAddr) -> Result<(), String> {
        let snap = self.inner.vaults.lock().unwrap().get(sync_id).cloned().ok_or_else(|| crate::i18n::t("errSyncVaultNotOpen"))?;
        let key = addr.to_string();
        if !self.inner.busy.lock().unwrap().insert(key.clone()) { return Ok(()); }
        let r = (|| {
            let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(4)).map_err(|e| e.to_string())?;
            s.set_read_timeout(Some(Duration::from_secs(60))).ok();
            let mut head = vec![b'S', sync_id.len() as u8];
            head.extend_from_slice(sync_id.as_bytes());
            s.write_all(&head).map_err(|e| e.to_string())?;
            let (mut t, remote) = handshake(&mut s, NOISE_SYNC, PROLOGUE_SYNC, &snap.me.private, None, true)?;
            send(&mut s, &mut t, hello(&snap, self.inner.tcp_port).as_bytes())?;
            let h: serde_json::Value = serde_json::from_slice(&recv(&mut s, &mut t)?).map_err(|e| e.to_string())?;
            let peer = check_member(&snap, &h, &remote)?;
            self.remember_peer(&peer.id, addr);
            self.exchange(&mut s, &mut t, &snap, &peer, h["fp"].as_str().unwrap_or(""), true)
        })();
        self.inner.busy.lock().unwrap().remove(&key);
        r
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
            _ => Err(crate::i18n::t("errSyncUnknownRequest")),
        };
        if let Err(e) = r { (self.inner.cb)(Event::Error(crate::i18n::tf("errSyncRequestFrom", &[("addr", &peer_addr.ip().to_string()), ("error", &e.to_string())]))); }
    }

    fn serve_sync(&self, s: &mut TcpStream, from: SocketAddr) -> Result<(), String> {
        // Für den Handschlag braucht es den eigenen Schlüssel; er hängt am Tresor. Da der Tresor erst mit der
        // ersten Nachricht feststeht, wird der Handschlag mit jedem geöffneten Tresor versucht, der passt:
        // Noise XX überträgt die Schlüssel verschlüsselt, der Responder muss seinen eigenen vorher wählen.
        // Lösung: die Kennung des Tresors kommt unverschlüsselt als Kopf (sie verrät nur „Cardfold-Tresor X“).
        let mut len = [0u8; 1];
        s.read_exact(&mut len).map_err(|e| e.to_string())?;
        let mut sid = vec![0u8; len[0] as usize];
        s.read_exact(&mut sid).map_err(|e| e.to_string())?;
        let sync_id = String::from_utf8_lossy(&sid).to_string();
        let snap = self.inner.vaults.lock().unwrap().get(&sync_id).cloned().ok_or_else(|| crate::i18n::t("errSyncVaultNotOpenHere"))?;
        let (mut t, remote) = handshake(s, NOISE_SYNC, PROLOGUE_SYNC, &snap.me.private, None, false)?;
        let h: serde_json::Value = serde_json::from_slice(&recv(s, &mut t)?).map_err(|e| e.to_string())?;
        let peer = check_member(&snap, &h, &remote)?;
        if let Some(p) = h["port"].as_u64() { self.remember_peer(&peer.id, SocketAddr::new(from.ip(), p as u16)); }
        send(s, &mut t, hello(&snap, self.inner.tcp_port).as_bytes())?;
        self.exchange(s, &mut t, &snap, &peer, h["fp"].as_str().unwrap_or(""), false)
    }

    fn exchange(&self, s: &mut TcpStream, t: &mut snow::TransportState, snap: &Snapshot, peer: &Member, their_fp: &str, first: bool) -> Result<(), String> {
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
        let (mut t, remote) = match handshake(s, NOISE_PAIR, PROLOGUE_PAIR, &snap.me.private, Some(&psk), false) {
            Ok(x) => x,
            Err(e) => {
                let mut o = self.inner.offer.lock().unwrap();
                if let Some(of) = o.as_mut() { of.failures += 1; if of.failures >= 5 { *o = None; (self.inner.cb)(Event::PairFailed(crate::i18n::t("errSyncTooManyCodes"))); } }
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
            if !gerufen { self.announce(true); gerufen = true; }
            std::thread::sleep(Duration::from_millis(300));
        }
        (letzter.0, Err(letzter.1))
    }

    /// Eine Anfrage an ein Handy. Fehler: (endgültig?, Absage); endgültig = das Handy hatte die Anfrage schon.
    fn chip_bei(&self, snap: &Snapshot, m: &Member, addr: SocketAddr, anfrage: &ChipAnfrage) -> Result<String, (bool, ChipAbsage)> {
        let vorher = |g: &str, t: String| (false, ChipAbsage::neu(g, &t));
        if !is_private(addr.ip()) { return Err(vorher(grund::NICHT_ERREICHBAR, format!("{addr}"))); }
        let strom = Arc::new(TcpStream::connect_timeout(&addr, Duration::from_secs(4)).map_err(|e| vorher(grund::NICHT_ERREICHBAR, e.to_string()))?);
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
        let sid = snap.group.sync_id.as_bytes();
        let mut head = vec![b'C', CHIP_VERSION, sid.len() as u8];
        head.extend_from_slice(sid);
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
        let (mut t, remote) = handshake(&mut s, NOISE_SYNC, PROLOGUE_CHIP, &snap.me.private, None, true).map_err(|e| vorher(grund::FEHLER, e))?;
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
        let snap = self.inner.vaults.lock().unwrap().get(&sync_id).cloned();
        let (tx, rx) = mpsc::channel();
        let status = if v[0] == 0 || v[0] > CHIP_VERSION { b'V' }
            else if !self.inner.chip_leser.load(Ordering::SeqCst) { b'K' }
            else if snap.is_none() { if self.inner.gesperrt.lock().unwrap().contains(&sync_id) { b'G' } else { b'T' } }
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
        let (mut t, remote) = handshake(s, NOISE_SYNC, PROLOGUE_CHIP, &snap.me.private, None, false)?;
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

    fn announce(&self, please: bool) {
        let Some(u) = &self.inner.udp else { return };
        let mut packets: Vec<Vec<u8>> = vec![];
        for s in self.inner.vaults.lock().unwrap().values() {
            let mut p = b"CFS1".to_vec();
            p.push(please as u8);
            p.extend_from_slice(&self.inner.tcp_port.to_be_bytes());
            p.extend_from_slice(&random::<8>());
            p.extend_from_slice(s.me.device_id.as_bytes());
            p.extend_from_slice(&s.fingerprint.as_bytes()[..16.min(s.fingerprint.len())]);
            let tag = mac(&s.group.secret, &p);
            p.extend_from_slice(&tag[..16]);
            packets.push(p);
        }
        if let Some(o) = self.inner.offer.lock().unwrap().as_ref().filter(|o| o.until > Instant::now()) {
            let name = self.inner.vaults.lock().unwrap().get(&o.sync_id).map(|s| format!("{} · {}", s.me.name, s.vault_name)).unwrap_or_default();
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
        let mut last = Instant::now() - Duration::from_secs(60);
        loop {
            std::thread::sleep(Duration::from_millis(500));
            let now = std::mem::take(&mut *self.inner.announce_now.lock().unwrap());
            let pairing = self.pairing_open();
            let every = if pairing { Duration::from_secs(2) } else { Duration::from_secs(15) };
            if now || last.elapsed() >= every {
                if self.inner.vaults.lock().unwrap().is_empty() && !pairing { continue; }
                self.announce(false);
                last = Instant::now();
            }
        }
    }

    fn udp_loop(&self) {
        let Some(u) = &self.inner.udp else { return };
        let mut buf = [0u8; 1500];
        loop {
            let Ok((n, from)) = u.recv_from(&mut buf) else { continue };
            if !is_private(from.ip()) { continue; }
            let p = &buf[..n];
            if p.starts_with(b"CFP1") && n >= 6 {
                if local_addrs().iter().any(|(ip, _)| IpAddr::V4(*ip) == from.ip()) && self.pairing_open() { continue; }
                let port = u16::from_be_bytes([p[4], p[5]]);
                (self.inner.cb)(Event::Found { label: String::from_utf8_lossy(&p[6..]).into(), addr: SocketAddr::new(from.ip(), port) });
            } else if p.starts_with(b"CFS1") && n == 4 + 1 + 2 + 8 + 16 + 16 + 16 {
                let (body, tag) = p.split_at(n - 16);
                let please = body[4] == 1;
                let port = u16::from_be_bytes([body[5], body[6]]);
                let dev = String::from_utf8_lossy(&body[15..31]).to_string();
                let fp = String::from_utf8_lossy(&body[31..47]).to_string();
                let snaps: Vec<Snapshot> = self.inner.vaults.lock().unwrap().values().cloned().collect();
                for s in snaps {
                    if mac(&s.group.secret, body)[..16] != *tag || dev == s.me.device_id { continue; }
                    if !s.members.iter().any(|m| m.id == dev && m.active()) { continue; }
                    let addr = SocketAddr::new(from.ip(), port);
                    self.remember_peer(&dev, addr);
                    let differs = !s.fingerprint.starts_with(&fp);
                    let due = {
                        let mut la = self.inner.last_auto.lock().unwrap();
                        let ok = la.get(&dev).is_none_or(|t| t.elapsed() >= AUTO_GAP);
                        if ok && (differs || please) { la.insert(dev.clone(), Instant::now()); }
                        ok
                    };
                    if (differs && due) || (please && differs) { self.spawn_sync(&s.group.sync_id, addr); }
                }
            }
        }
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
    serde_json::json!({"sync": s.group.sync_id, "id": s.me.device_id, "name": s.me.name, "fp": s.fingerprint, "port": port}).to_string()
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

fn handshake<S: Read + Write>(s: &mut S, pattern: &str, prologue: &[u8], private: &[u8], psk: Option<&[u8; 32]>, initiator: bool) -> Result<(snow::TransportState, Vec<u8>), String> {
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

    /// Keine 169.254-Adresse neben einer echten Heimnetzadresse; die Netzabfrage läuft ohne Absturz.
    #[test]
    fn eigene_adressen_und_netzprofil() {
        let a = local_addrs();
        if a.iter().any(|(ip, _)| !ip.is_link_local()) { assert!(a.iter().all(|(ip, _)| !ip.is_link_local()), "{a:?}"); }
        println!("Adressen: {a:?}, öffentliches Netz: {}", public_network());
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
