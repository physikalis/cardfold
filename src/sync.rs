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

use base64::Engine as _;
use blake2::digest::{KeyInit, Mac};
use blake2::{Blake2s256, Blake2sMac256, Digest};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const UDP_PORT: u16 = 47820;
pub const TCP_PORT: u16 = 47821;
const NOISE_SYNC: &str = "Noise_XX_25519_ChaChaPoly_BLAKE2s";
const NOISE_PAIR: &str = "Noise_XXpsk3_25519_ChaChaPoly_BLAKE2s";
const PROLOGUE_SYNC: &[u8] = b"cardfold-sync-1";
const PROLOGUE_PAIR: &[u8] = b"cardfold-pair-1";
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
        self.inner.vaults.lock().unwrap().insert(s.group.sync_id.clone(), s);
        *self.inner.announce_now.lock().unwrap() = true;
    }
    pub fn remove_vault(&self, sync_id: &str) { self.inner.vaults.lock().unwrap().remove(sync_id); }
    pub fn clear(&self) {
        self.inner.vaults.lock().unwrap().clear();
        *self.inner.offer.lock().unwrap() = None;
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
            let mut last = String::from("Kein Gerät erreichbar");
            for addr in addrs {
                if !is_private(addr.ip()) { last = format!("{addr} ist keine Adresse im eigenen Netz"); continue; }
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
        let mut t = handshake(&mut s, NOISE_PAIR, PROLOGUE_PAIR, &me.private, Some(&psk), true).map_err(|_| "Code falsch oder Verbindung gestört".to_string())?.0;
        send(&mut s, &mut t, serde_json::json!({"id": me.device_id, "name": me.name, "kind": this_kind()}).to_string().as_bytes())?;
        let head: serde_json::Value = serde_json::from_slice(&recv(&mut s, &mut t)?).map_err(|e| e.to_string())?;
        let body = recv(&mut s, &mut t)?;
        let (pw, bytes) = split_transfer(&body)?;
        let group = head["group"].as_str().and_then(Group::from_json).ok_or("Gruppendaten fehlen")?;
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
            if let Err(e) = a.sync_client(&sid, addr) { (a.inner.cb)(Event::Error(format!("Abgleich mit {addr}: {e}"))); }
        });
    }

    fn sync_client(&self, sync_id: &str, addr: SocketAddr) -> Result<(), String> {
        let snap = self.inner.vaults.lock().unwrap().get(sync_id).cloned().ok_or("Tresor nicht geöffnet")?;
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
            _ => Err("unbekannte Anfrage".into()),
        };
        if let Err(e) = r { (self.inner.cb)(Event::Error(format!("Anfrage von {}: {e}", peer_addr.ip()))); }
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
        let snap = self.inner.vaults.lock().unwrap().get(&sync_id).cloned().ok_or("Tresor hier nicht geöffnet")?;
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
            let o = o.as_ref().filter(|o| o.until > Instant::now()).ok_or("keine Kopplung angeboten")?;
            (o.sync_id.clone(), o.code.clone())
        };
        let snap = self.inner.vaults.lock().unwrap().get(&sync_id).cloned().ok_or("Tresor nicht geöffnet")?;
        let psk = spake(s, &code)?;
        let (mut t, remote) = match handshake(s, NOISE_PAIR, PROLOGUE_PAIR, &snap.me.private, Some(&psk), false) {
            Ok(x) => x,
            Err(e) => {
                let mut o = self.inner.offer.lock().unwrap();
                if let Some(of) = o.as_mut() { of.failures += 1; if of.failures >= 5 { *o = None; (self.inner.cb)(Event::PairFailed("Zu viele falsche Codes, Kopplung beendet".into())); } }
                return Err(format!("Kopplung abgelehnt: {e}"));
            }
        };
        let h: serde_json::Value = serde_json::from_slice(&recv(s, &mut t)?).map_err(|e| e.to_string())?;
        let member = Member { id: h["id"].as_str().ok_or("Gerätekennung fehlt")?.into(), name: h["name"].as_str().unwrap_or("Gerät").into(), public: remote, added: now_s(), removed: None, renamed: 0, kind: h["kind"].as_str().unwrap_or("pc").into() };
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
    if h["sync"].as_str() != Some(snap.group.sync_id.as_str()) { return Err("anderer Tresor".into()); }
    let id = h["id"].as_str().ok_or("Gerätekennung fehlt")?;
    let m = snap.members.iter().find(|m| m.id == id).ok_or("Gerät ist nicht gekoppelt")?;
    if !m.active() { return Err("Gerät wurde entfernt".into()); }
    if m.public != remote { return Err("Schlüssel passt nicht zum gekoppelten Gerät".into()); }
    Ok(m.clone())
}

fn join_transfer(pw: &str, bytes: &[u8]) -> Vec<u8> {
    let mut v = vec![pw.len() as u8];
    v.extend_from_slice(pw.as_bytes());
    v.extend_from_slice(bytes);
    v
}
fn split_transfer(b: &[u8]) -> Result<(String, Vec<u8>), String> {
    let n = *b.first().ok_or("leere Übertragung")? as usize;
    if b.len() < 1 + n { return Err("Übertragung unvollständig".into()); }
    Ok((String::from_utf8_lossy(&b[1..1 + n]).into(), b[1 + n..].to_vec()))
}

// ---- Rahmen und Handschlag ----------------------------------------------------------------

fn write_u32(s: &mut TcpStream, n: u32) -> Result<(), String> { s.write_all(&n.to_be_bytes()).map_err(|e| e.to_string()) }
/// Lesefehler verständlich: Ein vorzeitig geschlossener Strom heißt fast immer, dass die Gegenstelle ablehnt.
fn io_text(e: std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::UnexpectedEof { "Gegenstelle hat die Verbindung beendet (Gerät dort nicht oder nicht mehr gekoppelt?)".into() } else { e.to_string() }
}

fn read_u32(s: &mut TcpStream) -> Result<u32, String> { let mut b = [0u8; 4]; s.read_exact(&mut b).map_err(io_text)?; Ok(u32::from_be_bytes(b)) }
fn write_frame(s: &mut TcpStream, b: &[u8]) -> Result<(), String> { write_u32(s, b.len() as u32)?; s.write_all(b).map_err(|e| e.to_string()) }
fn read_frame(s: &mut TcpStream, max: usize) -> Result<Vec<u8>, String> {
    let n = read_u32(s)? as usize;
    if n > max { return Err("Nachricht zu groß".into()); }
    let mut b = vec![0u8; n];
    s.read_exact(&mut b).map_err(io_text)?;
    Ok(b)
}

/// SPAKE2 mit dem Kopplungscode; Ergebnis: 32 Byte für Noise-psk.
fn spake(s: &mut TcpStream, code: &str) -> Result<[u8; 32], String> {
    use spake2::{Ed25519Group, Identity as SpId, Password, Spake2};
    let (st, out) = Spake2::<Ed25519Group>::start_symmetric(&Password::new(code.as_bytes()), &SpId::new(b"cardfold-pair-1"));
    write_frame(s, &out)?;
    let inbound = read_frame(s, 256)?;
    let key = st.finish(&inbound).map_err(|e| format!("{e:?}"))?;
    let mut k = [0u8; 32];
    k.copy_from_slice(&Blake2s256::digest(&key));
    Ok(k)
}

fn handshake(s: &mut TcpStream, pattern: &str, prologue: &[u8], private: &[u8], psk: Option<&[u8; 32]>, initiator: bool) -> Result<(snow::TransportState, Vec<u8>), String> {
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
    let remote = hs.get_remote_static().ok_or("kein Schlüssel der Gegenseite")?.to_vec();
    Ok((hs.into_transport_mode().map_err(|e| e.to_string())?, remote))
}

fn send(s: &mut TcpStream, t: &mut snow::TransportState, data: &[u8]) -> Result<(), String> {
    write_u32(s, data.len() as u32)?;
    let mut buf = vec![0u8; 65535];
    for chunk in data.chunks(65000) {
        let n = t.write_message(chunk, &mut buf).map_err(|e| e.to_string())?;
        write_frame(s, &buf[..n])?;
    }
    s.flush().map_err(|e| e.to_string())
}

fn recv(s: &mut TcpStream, t: &mut snow::TransportState) -> Result<Vec<u8>, String> {
    let total = read_u32(s)? as usize;
    if total > MAX_MSG { return Err("Nachricht zu groß".into()); }
    let mut out = Vec::with_capacity(total);
    let mut buf = vec![0u8; 65535];
    while out.len() < total {
        let m = read_frame(s, 65535)?;
        let n = t.read_message(&m, &mut buf).map_err(|e| e.to_string())?;
        out.extend_from_slice(&buf[..n]);
    }
    Ok(out)
}
