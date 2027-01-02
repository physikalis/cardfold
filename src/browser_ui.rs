//! Browser-Anschluss in der App: lauscht nur auf 127.0.0.1, beantwortet die Anfragen der Erweiterungen (eigene und
//! „KeePassXC-Browser“) aus den geöffneten Tresoren und meldet Sperren und Entsperren.
//! Verknüpfen und Überschreiben einer Anmeldung fragt Cardfold vorher nach.
//!
//! Die Erweiterung hält Cardfold für beendet, wenn es 500 ms nicht antwortet. Ob ein Tresor offen und verknüpft ist,
//! steht deshalb in `STAND` und wird ohne den Oberflächenfaden beantwortet; alles andere läuft in eigenen Fäden.

use crate::browser::{self, Backend, GroupNode, Login, SetLogin, Session};
use crate::browser_eigen::{self, Bestand};
use crate::vault::Entry;
use crate::ruhe::Freigabe;
use crate::{ss, with_app, App, ConfirmAct, OV};
use serde_json::Value;
use sha2::Digest;
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

struct Server {
    token: String,
    port: u16,
    stop: AtomicBool,
    conns: Mutex<Vec<Arc<Mutex<TcpStream>>>>,
    /// Zeitpunkt der letzten Selbstprüfung (Portdatei, Registry)
    geprueft: Mutex<Instant>,
}

static SERVER: Mutex<Option<Arc<Server>>> = Mutex::new(None);

/// Ein offener Tresor, soweit sofortige Antworten ihn brauchen.
#[derive(Clone, PartialEq)]
pub(crate) struct Stand {
    hash: String,
    /// Verknüpfungen (Name, öffentlicher Schlüssel), bei offenen Tresoren nur die Namen in `KENNUNGEN`
    pub(crate) verknuepft: Vec<(String, String)>,
    /// Prüfsumme der Anmeldedaten; ändert sie sich, holt der Browser sie neu.
    inhalt: [u8; 32],
}

/// Stand eines Tresors mit den Verknüpfungen zu `namen` bzw. mit allen.
pub(crate) fn stand(o: &OV, namen: Option<&[String]>) -> Stand {
    let verknuepft = match namen {
        None => o.v.meta_mit(browser::ASSOC_PREFIX),
        Some(l) => l.iter().filter_map(|id| Some((id.clone(), o.v.meta_text(&format!("{}{id}", browser::ASSOC_PREFIX)).filter(|k| !k.is_empty())?))).collect(),
    };
    Stand { hash: tresor_hash(o), inhalt: inhalt(&o.live), verknuepft }
}
static STAND: Mutex<Vec<Stand>> = Mutex::new(Vec::new());
/// Namen von Verknüpfungen, nach denen eine Erweiterung schon gefragt hat.
static KENNUNGEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Zustimmungen „trotzdem ausfüllen“ (Eintrag, Ursprung der Seite, gültig bis), höchstens bis zum Sperren.
static ERLAUBT: Mutex<Vec<(String, String, Instant)>> = Mutex::new(Vec::new());
fn erlaubt(uuid: &str, ursprung: &str) -> bool {
    let mut g = ERLAUBT.lock().unwrap();
    g.retain(|x| x.2 > Instant::now());
    g.iter().any(|x| x.0 == uuid && x.1 == ursprung)
}
/// Zugestimmte unverschlüsselte Adressen im eigenen Netz, im Tresor: dieser Anfang und der Ursprung
const HTTP_OK: &str = "CARDFOLD_HTTP ";
/// Browser, in denen gerade KeePassXC-Browser verbunden ist
static KPXC: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn config_dir() -> PathBuf { crate::settings::config_dir() }
fn port_file() -> PathBuf { config_dir().join("browser.json") }

/// Antwort von Cardfold abwarten; der Auftrag läuft im Ereignisfaden. None = Cardfold beendet bzw. abgebrochen.
fn call<T: Send + 'static>(f: impl FnOnce(&mut App, mpsc::Sender<T>) + Send + 'static) -> Option<T> {
    let (tx, rx) = mpsc::channel();
    slint::invoke_from_event_loop(move || with_app(move |a| f(a, tx))).ok()?;
    rx.recv().ok()
}

pub(crate) struct UiBackend;

/// Gesperrte Tresore mit bleibendem Browser-Zugang für diese Anfrage öffnen (läuft im Faden der Anfrage, nie in der Oberfläche).
fn wecken() {
    static EINER: Mutex<()> = Mutex::new(());
    let _einer = EINER.lock().unwrap_or_else(|e| e.into_inner());
    for (p, pw, datei) in call(|a, tx| { let _ = tx.send(a.ruhe_auftraege()); }).unwrap_or_default() {
        let r = crate::vault::Vault::open_with(&p, &pw, datei);
        let _ = call(move |a, tx: mpsc::Sender<()>| { a.ruhe_geladen(&p, r); let _ = tx.send(()); });
    }
}

/// Karten und fremde Adressen aus einem gesperrten Tresor: erst Windows Hello, sonst das Hauptpasswort.
fn freigeben(uuid: &str) -> Result<(), u8> {
    let t0 = Instant::now();
    let mut gezeigt = false;
    loop {
        let u = uuid.to_string();
        match call(move |a, tx| { let _ = tx.send(a.ruhe_freigabe(&u)); }).ok_or(browser::E_NOT_OPENED)? {
            Freigabe::Ja => return Ok(()),
            #[cfg(windows)]
            Freigabe::Hello(p) => {
                if crate::hello::unlock(&p).is_err() { return Err(browser::E_CANCELLED); }
                call(move |a, tx: mpsc::Sender<()>| { a.ruhe_bestaetigt(&p); let _ = tx.send(()); });
            }
            #[cfg(not(windows))]
            Freigabe::Hello(_) => return Err(browser::E_CANCELLED),
            Freigabe::Entsperren(p) => {
                if !std::mem::replace(&mut gezeigt, true) { call(move |a, tx: mpsc::Sender<()>| { a.ruhe_entsperren(p); let _ = tx.send(()); }); }
                if t0.elapsed() > Duration::from_secs(120) { return Err(browser::E_CANCELLED); }
                std::thread::sleep(Duration::from_millis(400));
            }
        }
    }
}

/// Einmalcodes, die in weniger Sekunden ablaufen, kämen zu spät an: den nächsten abwarten.
const CODE_KNAPP: u64 = 4;

/// Holen; läuft der Code darin gleich ab, auf den nächsten warten und noch einmal holen.
fn frisch<T, E>(hole: impl Fn() -> Result<T, E>, rest: impl Fn(&T) -> Option<u64>, warten: impl Fn(Duration)) -> Result<T, E> {
    let r = hole()?;
    let Some(s) = rest(&r).filter(|s| *s < CODE_KNAPP) else { return Ok(r) };
    warten(Duration::from_secs(s));
    hole()
}

fn verknuepft(id: &str, key: &str) -> bool { STAND.lock().unwrap().iter().any(|t| t.verknuepft.iter().any(|(i, k)| i == id && k == key)) }

impl Backend for UiBackend {
    fn db_hash(&mut self, unlock: bool, bekannt: &[String]) -> Option<String> {
        let g = STAND.lock().unwrap();
        let t = g.iter().find(|t| bekannt.contains(&t.hash)).or(g.first()).map(|t| t.hash.clone());
        if t.is_none() && unlock { let _ = slint::invoke_from_event_loop(|| with_app(|a| a.br_entsperren())); }
        t
    }
    fn associate(&mut self, browser: &str, id_key: &str, hash: &str, eigene: bool) -> Result<String, u8> {
        let (b, k, h) = (browser.to_string(), id_key.to_string(), hash.to_string());
        call(move |a, tx| a.br_associate(b, k, h, eigene, tx)).unwrap_or(Err(browser::E_CANCELLED))
    }
    fn test_associate(&mut self, id: &str, key: &str) -> Result<bool, u8> {
        if verknuepft(id, key) { return Ok(true); }
        {
            let mut k = KENNUNGEN.lock().unwrap();
            if k.iter().any(|k| k == id) { return Ok(false); }
            k.insert(0, id.to_string());
            k.truncate(32);
        }
        // Erste Frage nach diesem Namen: im Tresor nachsehen. Ist die Oberfläche gerade beschäftigt, gilt der Tresor
        // so lange als gesperrt; danach fragt die Erweiterung auf „database-unlocked“ hin noch einmal.
        let (tx, rx) = mpsc::channel();
        let gefragt = slint::invoke_from_event_loop(move || with_app(move |a| { a.br_stand(); if tx.send(()).is_err() { broadcast(false); } }));
        if gefragt.is_err() || rx.recv_timeout(Duration::from_millis(300)).is_err() { return Err(browser::E_NOT_OPENED); }
        Ok(verknuepft(id, key))
    }
    fn logins(&mut self, keys: &[(String, String)], url: &str, _submit: &str) -> Result<Vec<Login>, u8> {
        wecken();
        let (keys, url) = (keys.to_vec(), url.to_string());
        call(move |a, tx| { let _ = tx.send(a.br_logins(&keys, &url)); }).unwrap_or(Err(browser::E_NOT_OPENED))
    }
    fn set_login(&mut self, keys: &[(String, String)], l: SetLogin) -> Result<(), u8> {
        wecken();
        let keys = keys.to_vec();
        call(move |a, tx| a.br_set_login(&keys, l, tx)).unwrap_or(Err(browser::E_CANCELLED))
    }
    fn generate_password(&mut self) -> Option<String> {
        call(|a, tx| {
            let w = a.w();
            let _ = tx.send(crate::settings::generate(w.get_gen_length().max(16.0) as usize, w.get_gen_lower(), w.get_gen_upper(), w.get_gen_digits(), w.get_gen_symbols(), w.get_gen_ambiguous()));
        }).flatten()
    }
    fn lock(&mut self) { call(|a, tx| { a.lock(); a.ruhe_ende(); let _ = tx.send(()); }); }
    fn groups(&mut self, keys: &[(String, String)]) -> Result<GroupNode, u8> {
        wecken();
        let keys = keys.to_vec();
        call(move |a, tx| { let _ = tx.send(a.br_groups(&keys)); }).unwrap_or(Err(browser::E_NOT_OPENED))
    }
    fn create_group(&mut self, keys: &[(String, String)], path: &str) -> Result<(String, String), u8> {
        wecken();
        let (keys, path) = (keys.to_vec(), path.to_string());
        call(move |a, tx| { let _ = tx.send(a.br_create_group(&keys, &path)); }).unwrap_or(Err(browser::E_CREATE_GROUP))
    }
    fn totp(&mut self, uuid_hex: &str) -> Option<String> {
        wecken();
        let uuid = browser::hex_to_b64(uuid_hex)?;
        let hole = || { let u = uuid.clone(); call(move |a, tx| { let _ = tx.send(a.br_totp(&u)); }).flatten().ok_or(()) };
        frisch(hole, |(_, rest)| Some(*rest), std::thread::sleep).ok().map(|c| c.0)
    }
    fn autotype(&mut self, suche: &str) {
        #[cfg(any(windows, target_os = "linux"))]
        if crate::autotype_geht() {
            let (fenster, suche) = (crate::autotype::foreground(), suche.to_string());
            let _ = slint::invoke_from_event_loop(move || with_app(move |a| a.autotype_suchen(fenster, &suche)));
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        let _ = suche;
    }
    fn kpxc(&self, browser: &str) -> bool {
        // Die eigene Erweiterung heißt auch in Edge „Chrome“ (gleiche Kennung).
        KPXC.lock().unwrap().iter().any(|b| (b == "Firefox") == (browser == "Firefox"))
    }
    fn eigen(&mut self, action: &str, keys: &[(String, String)], m: &Value) -> Result<Value, u8> {
        wecken();
        let karte = || m["rollen"].as_array().is_some_and(|r| r.iter().any(|r| matches!(r.as_str(), Some("number" | "exp" | "cvv"))));
        if action == "cardfold-fremd" || (action == "cardfold-werte" && karte()) {
            if let Some(u) = browser::hex_to_b64(m["uuid"].as_str().unwrap_or("")) { freigeben(&u)?; }
        }
        let hole = || {
            let (action, keys, m) = (action.to_string(), keys.to_vec(), m.clone());
            call(move |a, tx| a.br_eigen(&action, &keys, &m, tx)).unwrap_or(Err(browser::E_CANCELLED))
        };
        frisch(hole, |r| r["rest"].as_u64(), std::thread::sleep)
    }
}

/// Lauscher starten (falls nicht schon aktiv) und Port samt Zugangsschlüssel für `cardfold-browser.exe` ablegen.
pub fn start() -> Result<(), String> {
    let mut g = SERVER.lock().unwrap();
    if g.is_some() { return Ok(()); }
    let l = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| e.to_string())?;
    let port = l.local_addr().map_err(|e| e.to_string())?.port();
    let mut t = [0u8; 32];
    getrandom::fill(&mut t).map_err(|e| e.to_string())?;
    let srv = Arc::new(Server { token: browser::hex(&t), port, stop: AtomicBool::new(false), conns: Mutex::new(vec![]), geprueft: Mutex::new(Instant::now()) });
    srv.port_ablegen().map_err(|e| e.to_string())?;
    let s2 = srv.clone();
    std::thread::spawn(move || {
        for c in l.incoming() {
            if s2.stop.load(Ordering::SeqCst) { break; }
            if let Ok(c) = c { let s3 = s2.clone(); std::thread::spawn(move || connection(c, s3, Duration::from_secs(5))); }
        }
    });
    *g = Some(srv);
    Ok(())
}

impl Server {
    fn port_ablegen(&self) -> std::io::Result<()> {
        let _ = std::fs::create_dir_all(config_dir());
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create(true).truncate(true);
        // Nur für den eigenen Benutzer; unter Windows schützt das Profil.
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
        std::io::Write::write_all(&mut o.open(port_file())?, serde_json::json!({"port": self.port, "token": self.token, "pid": std::process::id()}).to_string().as_bytes())
    }

    /// Fehlt die Portdatei oder zeigt sie auf ein beendetes Cardfold, eigene wieder ablegen.
    fn port_heilen(&self) {
        let t = std::fs::read_to_string(port_file()).unwrap_or_default();
        if t.contains(&self.token) { return; }
        let fremd = serde_json::from_str::<Value>(&t).ok().and_then(|v| u16::try_from(v["port"].as_u64()?).ok());
        if fremd.is_some_and(|p| TcpStream::connect_timeout(&([127, 0, 0, 1], p).into(), Duration::from_millis(300)).is_ok()) { return; }
        if !self.stop.load(Ordering::SeqCst) { let _ = self.port_ablegen(); }
    }
}

/// Lauscher beenden, Portdatei löschen, Verbindungen trennen (in dieser Folge: Der Vermittler sucht danach sofort neu).
pub fn stop() {
    let Some(srv) = SERVER.lock().unwrap().take() else { return };
    srv.stop.store(true, Ordering::SeqCst);
    // Nur die eigene Portdatei löschen (ein zweites Cardfold könnte inzwischen eine eigene geschrieben haben).
    if std::fs::read_to_string(port_file()).is_ok_and(|t| t.contains(&srv.token)) { let _ = std::fs::remove_file(port_file()); }
    for c in srv.conns.lock().unwrap().drain(..) { let _ = c.lock().unwrap().shutdown(std::net::Shutdown::Both); }
    let _ = TcpStream::connect(("127.0.0.1", srv.port));
}

/// Selbstheilung der Portdatei gleich ausführen (sonst alle 10 s).
#[cfg(test)]
pub(crate) fn port_pruefen() -> PathBuf { if let Some(s) = SERVER.lock().unwrap().clone() { s.port_heilen(); } port_file() }

pub fn running() -> bool { SERVER.lock().unwrap().is_some() }

/// „database-locked“ bzw. „database-unlocked“ an alle verbundenen Browser.
fn broadcast(locked: bool) {
    let Some(srv) = SERVER.lock().unwrap().clone() else { return };
    let msg = if locked { br#"{"action":"database-locked"}"#.as_slice() } else { br#"{"action":"database-unlocked"}"#.as_slice() };
    for c in srv.conns.lock().unwrap().iter() { let _ = browser::write_frame(&mut *c.lock().unwrap(), msg); }
}

/// `frist` gilt nur für die Anmeldung; danach darf der Browser beliebig lange schweigen.
fn connection(c: TcpStream, srv: Arc<Server>, frist: Duration) {
    let _ = c.set_nodelay(true);
    let _ = c.set_read_timeout(Some(frist));
    // Ein hängender Vermittler darf den Oberflächenfaden (broadcast) nicht aufhalten.
    let _ = c.set_write_timeout(Some(Duration::from_secs(1)));
    let mut r = match c.try_clone() { Ok(r) => r, Err(_) => return };
    let Ok(Some(hello)) = browser::read_frame(&mut r) else { return };
    let Ok(h) = serde_json::from_slice::<Value>(&hello) else { return };
    use crate::browser_schluessel::{gleich, nachweis};
    let frage = h["frage"].as_str().unwrap_or("");
    if frage.is_empty() || !gleich(h["nachweis"].as_str().unwrap_or(""), &nachweis(&srv.token, frage, "vermittler")) { return; }
    // Unter Windows hat die Kopie `r` ihre eigene Frist: An `c` aufgehoben, liefe sie weiter und trennte jede ruhende Verbindung.
    if r.set_read_timeout(None).is_err() { return; }
    let antwort = serde_json::json!({"nachweis": nachweis(&srv.token, frage, "cardfold")});
    if browser::write_frame(&mut &c, antwort.to_string().as_bytes()).is_err() { return; }
    let w = Arc::new(Mutex::new(c));
    srv.conns.lock().unwrap().push(w.clone());
    let mut ses = Session::new(h["browser"].as_str().unwrap_or("Browser"));
    ses.eigene = h["eigene"] == true;
    let name = h["browser"].as_str().unwrap_or("").to_string();
    if !ses.eigene { KPXC.lock().unwrap().push(name.clone()); }
    let eigene = ses.eigene;
    while let Ok(Some(f)) = browser::read_frame(&mut r) {
        let Ok(req) = serde_json::from_slice::<Value>(&f) else { continue };
        if let Some(k) = browser::Schluessel::aus_uebergabe(&req) { ses.uebernehmen(k); continue; }
        if Session::eilig(&req) { antworten(&mut ses, &req, &w); continue; }
        // Rückfragen und beschäftigte Oberfläche: Die Verbindung bleibt dabei ansprechbar.
        let (mut ses, w) = (ses.clone(), w.clone());
        std::thread::spawn(move || antworten(&mut ses, &req, &w));
    }
    srv.conns.lock().unwrap().retain(|x| !Arc::ptr_eq(x, &w));
    if !eigene { let mut k = KPXC.lock().unwrap(); if let Some(i) = k.iter().position(|b| *b == name) { k.remove(i); } }
}

fn antworten(ses: &mut Session, req: &Value, w: &Mutex<TcpStream>) {
    if let Some(out) = ses.handle(&mut UiBackend, req) { let _ = browser::write_frame(&mut *w.lock().unwrap(), out.to_string().as_bytes()); }
}

// ---- Anmeldung beim Browser (Windows-Registry) ----------------------------------------------------

#[cfg(windows)]
mod reg {
    use std::os::windows::process::CommandExt;
    use std::path::Path;
    use std::process::Command;
    const NO_WINDOW: u32 = 0x0800_0000;
    /// (Registry-Schlüssel, Beschreibungsdatei). Brave, Vivaldi und Opera lesen den Chrome-Schlüssel.
    const ORTE: [(&str, &str); 4] = [("Mozilla", "firefox"), ("Google\\Chrome", "chrome"), ("Chromium", "chrome"), ("Microsoft\\Edge", "chrome")];

    /// Ein Eintrag je Browser und Erweiterung.
    pub struct Platz { pub key: String, pub kind: &'static str, pub host: &'static str }
    impl Platz { pub fn manifest(&self) -> std::path::PathBuf { super::manifest(self.host, self.kind) } }

    /// Die Reihenfolge ist fest: Nach ihr heißen die Sicherungen in `browser-vorher`.
    pub fn plaetze() -> Vec<Platz> {
        [crate::browser::HOST_NAME, crate::browser::HOST_EIGEN].into_iter().flat_map(|host| ORTE.into_iter().map(move |(ort, kind)|
            Platz { key: format!("HKCU\\Software\\{ort}\\NativeMessagingHosts\\{host}"), kind, host })).collect()
    }
    fn reg(args: &[&str]) -> bool {
        Command::new("reg").args(args).creation_flags(NO_WINDOW).output().map(|o| o.status.success()).unwrap_or(false)
    }
    pub fn exists(key: &str) -> bool { reg(&["query", key]) }
    /// Weder Werte noch Unterschlüssel.
    pub fn is_empty(key: &str) -> bool {
        Command::new("reg").args(["query", key]).creation_flags(NO_WINDOW).output()
            .is_ok_and(|o| o.status.success() && o.stdout.iter().all(u8::is_ascii_whitespace))
    }
    pub fn export(key: &str, file: &Path) -> bool { reg(&["export", key, &file.display().to_string(), "/y"]) }
    pub fn import(file: &Path) -> bool { reg(&["import", &file.display().to_string()]) }
    pub fn set_default(key: &str, value: &str) -> bool { reg(&["add", key, "/ve", "/t", "REG_SZ", "/d", value, "/f"]) }
    pub fn delete(key: &str) -> bool { reg(&["delete", key, "/f"]) }
    /// Standardwert direkt aus der Registry: die Ausgabe von `reg query` verfälscht Umlaute in Pfaden.
    pub fn query_default(key: &str) -> Option<String> {
        use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
        let sub: Vec<u16> = key.strip_prefix("HKCU\\")?.encode_utf16().chain([0]).collect();
        let mut buf = [0u16; 1024];
        let mut len = std::mem::size_of_val(&buf) as u32;
        let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, sub.as_ptr(), std::ptr::null(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut len) };
        (r == 0).then(|| String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]))
    }
}

fn backup_dir() -> PathBuf { config_dir().join("browser-vorher") }

/// Übergeordnete Schlüssel unterhalb von `HKCU\Software`, der nächste zuerst.
#[cfg(windows)]
fn parents(key: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(key), |k| k.rsplit_once('\\').map(|(p, _)| p)).skip(1).take_while(|k| k.matches('\\').count() >= 2)
}

/// Erweiterungen, die den Vermittler starten dürfen. Die eigene hat außerhalb des Chrome-Stores die Kennung aus dem
/// Schlüssel in `browser/erweiterung/manifest.chromium.json`; die Kennungen aus den Stores hier ergänzen.
const EIGENE_CHROMIUM: [&str; 1] = ["ddfpffpdhhaodfigmlpdlofbeknjgmgn"];
const KPXC_CHROMIUM: [&str; 2] = ["pdffhmdngciaglkoonimfcmckehcpafo", "oboonakemofpalcgghocfoadofidjkkk"];

/// Der Vermittler neben dem Hauptprogramm
fn vermittler() -> Result<PathBuf, String> {
    let p = std::env::current_exe().map_err(|e| e.to_string())?.with_file_name(format!("cardfold-browser{}", std::env::consts::EXE_SUFFIX));
    if p.is_file() { Ok(p) } else { Err(crate::i18n::tf("errFileMissing", &[("path", &p.display().to_string())])) }
}

/// Gehört die Datei zu einer fest installierten Fassung (Setup bzw. Linux-Paket)?
fn fest(programm: &std::path::Path) -> bool { programm.with_file_name("unins000.exe").is_file() || programm.starts_with("/usr") || programm.starts_with("/opt") }

fn ziel(beschreibung: &std::path::Path) -> Option<PathBuf> {
    serde_json::from_str::<Value>(&std::fs::read_to_string(beschreibung).ok()?).ok()?["path"].as_str().map(PathBuf::from)
}

fn ist_vermittler(p: &std::path::Path) -> bool { p.file_name().is_some_and(|n| n == "cardfold-browser.exe" || n == "cardfold-browser") }

#[cfg(windows)]
fn manifest(host: &str, kind: &str) -> PathBuf {
    config_dir().join(format!("cardfold-{}-{kind}.json", if host == browser::HOST_EIGEN { "eigen" } else { "browser" }))
}

fn beschreibung(host: &str, kind: &str, programm: &std::path::Path) -> Value {
    let eigen = host == browser::HOST_EIGEN;
    let mut m = serde_json::json!({"name": host, "description": if eigen { "Cardfold" } else { "Cardfold (kompatibel mit KeePassXC-Browser)" },
                                   "path": programm.display().to_string(), "type": "stdio"});
    if kind == "firefox" { m["allowed_extensions"] = serde_json::json!([if eigen { "cardfold@physikalis.de" } else { "keepassxc-browser@keepassxc.org" }]); } else {
        let ids: &[&str] = if eigen { &EIGENE_CHROMIUM } else { &KPXC_CHROMIUM };
        m["allowed_origins"] = ids.iter().map(|i| format!("chrome-extension://{i}/")).collect();
    }
    m
}

/// Wem gehört ein Eintrag (Registry-Schlüssel bzw. unter Linux die Datei)?
#[derive(Debug, PartialEq)]
enum Eintrag { Eigener, Frei, /// Datei oder Programm fehlt, oder (aus Sicht einer Installation) eine tragbare oder lose Fassung
    Verwaist, Fremd }

/// `wert` = eingetragene Beschreibungsdatei, `manifest`/`programm` = die eigenen, `installiert` = dieses Cardfold kam per Setup.
fn beurteilen(wert: Option<&str>, manifest: &std::path::Path, programm: &std::path::Path, installiert: bool) -> Eintrag {
    let Some(w) = wert.filter(|w| !w.is_empty()) else { return Eintrag::Frei };
    let Some(ziel) = ziel(std::path::Path::new(w)).filter(|z| z.is_file()) else { return Eintrag::Verwaist };
    if ziel == programm { return if std::path::Path::new(w) == manifest { Eintrag::Eigener } else { Eintrag::Verwaist }; }
    if installiert && ist_vermittler(&ziel) && !fest(&ziel) { Eintrag::Verwaist } else { Eintrag::Fremd }
}

/// Cardfold als Native-Messaging-Programm eintragen; vorherige Einträge (z. B. von KeePassXC) werden gesichert.
/// `alle` = Schalter in den Einstellungen; sonst nur freie und verwaiste Plätze (Selbstheilung).
#[cfg(windows)]
pub fn register(alle: bool) -> Result<(), String> {
    let programm = vermittler()?;
    let installiert = matches!(crate::update::installiert(), Some(crate::update::Art::Alle | crate::update::Art::Benutzer));
    for (i, p) in reg::plaetze().iter().enumerate() {
        let (key, manifest) = (p.key.as_str(), p.manifest());
        let wert = reg::query_default(key);
        let stand = beurteilen(wert.as_deref(), &manifest, &programm, installiert);
        if !alle && stand == Eintrag::Fremd { continue; }
        // Auch beim eigenen Eintrag: Eine neue Fassung kann weitere Erweiterungen zulassen.
        let inhalt = serde_json::to_string_pretty(&beschreibung(p.host, p.kind, &programm)).unwrap();
        if std::fs::read_to_string(&manifest).ok().as_ref() != Some(&inhalt) { std::fs::write(&manifest, inhalt).map_err(|e| e.to_string())?; }
        if !alle && stand == Eintrag::Eigener { continue; }
        std::fs::create_dir_all(backup_dir()).map_err(|e| e.to_string())?;
        let bak = backup_dir().join(format!("{i}.reg"));
        let absent = backup_dir().join(format!("{i}.fehlte"));
        // Nur sichern, solange noch keine eigene Sicherung da ist (zweimal Einschalten überschreibt sie nicht).
        if !bak.exists() && !absent.exists() {
            if stand == Eintrag::Fremd {
                if !reg::export(key, &bak) { return Err(crate::i18n::tf("errRegBackup", &[("key", key)])); }
            } else {
                // Merken, welche Elternschlüssel erst durch uns entstehen (z. B. ohne installiertes Chromium).
                let new: Vec<&str> = parents(key).filter(|k| !reg::exists(k)).collect();
                std::fs::write(&absent, new.join("\n")).map_err(|e| e.to_string())?;
            }
        }
        if !reg::set_default(key, &manifest.display().to_string()) { return Err(crate::i18n::tf("errRegWrite", &[("key", key)])); }
    }
    Ok(())
}

/// Eigene Einträge entfernen und die gesicherten wiederherstellen.
#[cfg(windows)]
pub fn unregister() -> Result<(), String> {
    for (i, p) in reg::plaetze().iter().enumerate() {
        let key = p.key.as_str();
        let bak = backup_dir().join(format!("{i}.reg"));
        let absent = backup_dir().join(format!("{i}.fehlte"));
        let current = reg::query_default(key);
        let ours = current.as_deref() == Some(p.manifest().display().to_string().as_str());
        // Inzwischen von jemand anderem eingetragen (anderes Cardfold, KeePassXC): stehen lassen.
        if current.is_some() && !ours {
            let _ = std::fs::remove_file(&bak);
            let _ = std::fs::remove_file(&absent);
        } else if bak.exists() {
            let _ = reg::delete(key);
            if !reg::import(&bak) { return Err(crate::i18n::tf("errRegRestore", &[("key", key)])); }
            let _ = std::fs::remove_file(&bak);
        } else {
            if ours { let _ = reg::delete(key); }
            let new = std::fs::read_to_string(&absent).unwrap_or_default();
            for parent in parents(key).filter(|p| new.lines().any(|l| l == *p)) {
                if reg::is_empty(parent) { let _ = reg::delete(parent); }
            }
            let _ = std::fs::remove_file(&absent);
        }
    }
    let _ = std::fs::remove_dir(backup_dir());
    for p in reg::plaetze() { let _ = std::fs::remove_file(p.manifest()); }
    Ok(())
}

/// Linux: Die Browser lesen Beschreibungsdateien aus festen Ordnern. Die Wurzelordner kommen herein, damit der Test die
/// Dateilogik auch unter Windows prüft.
#[cfg(any(unix, test))]
mod dateien {
    use super::{beschreibung, beurteilen, ist_vermittler, ziel, Eintrag};
    use std::path::{Path, PathBuf};
    const CHROMIUM: [&str; 6] = ["google-chrome", "chromium", "BraveSoftware/Brave-Browser", "vivaldi", "microsoft-edge", "opera"];

    pub struct Orte { pub heim: PathBuf, pub config: PathBuf, pub sicherung: PathBuf }
    struct Platz { datei: PathBuf, sicherung: PathBuf, kind: &'static str, host: &'static str }

    impl Orte {
        /// Firefox immer (er legt seinen Ordner sonst erst beim ersten Start an), die übrigen nur, wenn es sie hier gibt.
        fn plaetze(&self) -> Vec<Platz> {
            let chrom = CHROMIUM.iter().map(|b| (*b, self.config.join(b))).filter(|(_, o)| o.is_dir()).map(|(b, o)| (b, o.join("NativeMessagingHosts"), "chrome"));
            std::iter::once(("firefox", self.heim.join(".mozilla/native-messaging-hosts"), "firefox")).chain(chrom).flat_map(|(name, ordner, kind)|
                [crate::browser::HOST_NAME, crate::browser::HOST_EIGEN].map(|host| Platz {
                    datei: ordner.join(format!("{host}.json")), sicherung: self.sicherung.join(format!("{} {host}.json", name.replace('/', " "))), kind, host })).collect()
        }

        pub fn eintragen(&self, programm: &Path, alle: bool, installiert: bool) -> Result<(), String> {
            for p in self.plaetze() {
                let pfad = p.datei.display().to_string();
                let wert = p.datei.is_file().then_some(pfad.as_str());
                let stand = beurteilen(wert, &p.datei, programm, installiert);
                if !alle && stand == Eintrag::Fremd { continue; }
                let inhalt = serde_json::to_string_pretty(&beschreibung(p.host, p.kind, programm)).unwrap();
                if std::fs::read_to_string(&p.datei).ok().as_ref() == Some(&inhalt) { continue; }
                // Nur sichern, solange noch keine Sicherung da ist (zweimal Einschalten überschreibt sie nicht).
                if stand == Eintrag::Fremd && !p.sicherung.exists() {
                    std::fs::create_dir_all(&self.sicherung).and_then(|_| std::fs::copy(&p.datei, &p.sicherung)).map_err(|_| crate::i18n::tf("errRegBackup", &[("key", &pfad)]))?;
                }
                // Über eine Nebendatei: Der Browser sieht nie eine halbe, und eine Verknüpfung wird ersetzt statt beschrieben.
                let neu = p.datei.with_extension("neu");
                std::fs::create_dir_all(p.datei.parent().unwrap()).and_then(|_| std::fs::write(&neu, inhalt)).and_then(|_| std::fs::rename(&neu, &p.datei))
                    .map_err(|_| crate::i18n::tf("errRegWrite", &[("key", &pfad)]))?;
            }
            Ok(())
        }

        pub fn austragen(&self, programm: &Path) -> Result<(), String> {
            for p in self.plaetze() {
                // Inzwischen von jemand anderem eingetragen (anderes Cardfold, KeePassXC): stehen lassen.
                let fremd = p.datei.is_file() && !ziel(&p.datei).is_some_and(|z| z == programm || (ist_vermittler(&z) && !z.is_file()));
                if !fremd {
                    let _ = std::fs::remove_file(&p.datei);
                    if p.sicherung.is_file() {
                        std::fs::copy(&p.sicherung, &p.datei).map_err(|_| crate::i18n::tf("errRegRestore", &[("key", &p.datei.display().to_string())]))?;
                    }
                }
                let _ = std::fs::remove_file(&p.sicherung);
                // Nur leere Ordner verschwinden.
                let ordner = p.datei.parent().unwrap();
                if std::fs::remove_dir(ordner).is_ok() && p.kind == "firefox" { let _ = std::fs::remove_dir(ordner.parent().unwrap()); }
            }
            let _ = std::fs::remove_dir(&self.sicherung);
            Ok(())
        }
    }
}

#[cfg(unix)]
fn orte() -> Option<dateien::Orte> {
    let heim = PathBuf::from(std::env::var_os("HOME").filter(|h| !h.is_empty())?);
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| heim.join(".config"));
    Some(dateien::Orte { heim, config, sicherung: backup_dir() })
}
/// `alle` = Schalter in den Einstellungen; sonst nur freie und verwaiste Plätze (Selbstheilung).
#[cfg(unix)]
pub fn register(alle: bool) -> Result<(), String> {
    let programm = vermittler()?;
    orte().ok_or("HOME")?.eintragen(&programm, alle, fest(&programm))
}
/// Eigene Dateien entfernen und die gesicherten wiederherstellen.
#[cfg(unix)]
pub fn unregister() -> Result<(), String> {
    let programm = std::env::current_exe().map_err(|e| e.to_string())?.with_file_name("cardfold-browser");
    orte().map_or(Ok(()), |o| o.austragen(&programm))
}

/// Selbstheilung: eigene Portdatei und freie oder verwaiste Einträge wieder anlegen. Nicht im Oberflächenfaden.
/// Eine lose exe (Entwicklung) trägt sich nur über den Schalter ein.
fn heilen(srv: &Server) {
    srv.port_heilen();
    if crate::update::installiert().is_some() || vermittler().is_ok_and(|p| fest(&p)) { let _ = register(false); }
}

/// Rückfrage im Bestätigungsdialog, Antwort geht an den wartenden Browser. Der Tresor steht mit seiner Kennung darin:
/// Während der Dialog offen ist, kann ein anderer geschlossen werden.
pub enum BrAsk {
    Associate { hash: String, id: String, key: String, tx: mpsc::Sender<Result<String, u8>> },
    Update { hash: String, uuid: String, login: String, password: String, tx: mpsc::Sender<Result<(), u8>> },
    Adresse { hash: String, uuid: String, url: String, tx: mpsc::Sender<Result<Value, u8>> },
    /// Ausfüllen, obwohl die Adresse nicht passt oder die Seite unverschlüsselt ist; `m` = die Anfrage.
    /// `merken`: Tresor, in dem die Zustimmung für ein Gerät im eigenen Netz bleibt.
    Fremd { uuid: String, ursprung: String, merken: Option<String>, m: Value, tx: mpsc::Sender<Result<Value, u8>> },
}

fn tresor_hash(o: &OV) -> String { browser::hex(&sha2::Sha256::digest(o.v.root_hex().as_bytes())) }

/// Prüfsumme über alles, was der Browser aus einem Tresor bekommt.
fn inhalt(live: &[Entry]) -> [u8; 32] {
    let mut h = sha2::Sha256::new();
    for e in live {
        let mut f: Vec<(&String, &String)> = e.values.iter().filter(|(k, _)| matches!(k.as_str(), "URL" | "UserName" | "Password" | "Card Number" | "Member Number" | "Customer Number")
            || crate::adressen::ist_weitere(k) || crate::totp::is_otp_key(k) || k.starts_with(browser::KPH)).collect();
        f.sort();
        for t in [&e.uuid, &e.title, &e.folder].into_iter().chain(f.into_iter().flat_map(|(k, v)| [k, v])) { h.update((t.len() as u64).to_le_bytes()); h.update(t); }
        h.update([0xff]);
    }
    h.finalize().into()
}

impl App {
    fn br_raise(&mut self) { self.kurz_zeigen(); }

    /// „Entsperren“ im Browser: gleich das Passwortfeld des zuletzt benutzten Tresors zeigen, nicht erst die Liste.
    fn br_entsperren(&mut self) {
        self.br_raise();
        if self.vaults.is_empty() && self.w().get_start_mode() == "list" { self.open_recent(0); }
    }

    /// Jede Sekunde: geänderte Tresore melden, ab und zu Portdatei und Registry prüfen.
    pub(crate) fn br_tick(&mut self) {
        if self.confirm.is_none() { if let Some((titel, text, knopf, a)) = self.br_wartend.take() { self.br_ask(titel, text, knopf, a); } }
        let Some(srv) = SERVER.lock().unwrap().clone() else { return };
        self.br_stand();
        let mut g = srv.geprueft.lock().unwrap();
        if g.elapsed() < Duration::from_secs(10) { return; }
        *g = Instant::now();
        drop(g);
        std::thread::spawn(move || heilen(&srv));
    }

    /// Stand für sofortige Antworten erneuern; hat sich etwas geändert, erfahren es die Browser.
    pub(crate) fn br_stand(&mut self) {
        let ids = KENNUNGEN.lock().unwrap().clone();
        // Ruhende zählen mit: Für den Browser ändert das Sperren dann nichts.
        let neu: Vec<Stand> = self.vaults.iter().map(|o| stand(o, Some(&ids))).chain(self.ruhend.iter().map(|r| r.stand.clone())).collect();
        let alt = std::mem::replace(&mut *STAND.lock().unwrap(), neu.clone());
        let kern = |s: &[Stand]| s.iter().map(|t| (t.hash.clone(), t.inhalt)).collect::<Vec<_>>();
        if neu.is_empty() { ERLAUBT.lock().unwrap().clear(); }
        if kern(&alt) != kern(&neu) { broadcast(neu.is_empty()); }
    }

    fn br_vi(&self, hash: &str) -> Option<usize> { self.vaults.iter().position(|o| tresor_hash(o) == hash) }

    /// Rückfrage für den Browser; eine andere offene Rückfrage geht vor, diese folgt danach (`br_tick`).
    fn br_ask(&mut self, titel: &'static str, text: String, knopf: &'static str, a: BrAsk) {
        self.br_raise();
        if self.confirm.as_ref().is_some_and(|c| !matches!(c, ConfirmAct::Browser(_))) { self.br_wartend = Some((titel, text, knopf, a)); return; }
        self.ask(self.t(titel), text, self.t(knopf), false, ConfirmAct::Browser(a));
    }

    /// Zwei-Faktor-Code eines Eintrags (Kennung Base64) aus den geöffneten Tresoren und seine restlichen Sekunden.
    pub(crate) fn br_totp(&mut self, uuid: &str) -> Option<(String, u64)> { self.mit_ruhenden(|a| a.br_totp_(uuid)) }

    fn br_totp_(&self, uuid: &str) -> Option<(String, u64)> {
        self.vaults.iter().find_map(|o| o.entry(uuid)).and_then(|e| crate::totp::from_values(&e.values)).map(|t| (t.code(), t.remaining()))
    }

    /// Tresore, mit denen einer der Schlüssel verknüpft ist.
    pub(crate) fn br_vaults(&self, keys: &[(String, String)]) -> Vec<usize> {
        (0..self.vaults.len()).filter(|&vi| keys.iter().any(|(id, key)| {
            self.vaults[vi].v.meta_text(&format!("{}{id}", browser::ASSOC_PREFIX)).is_some_and(|k| !k.is_empty() && k == *key)
        })).collect()
    }

    pub(crate) fn br_associate(&mut self, browser_name: String, key: String, hash: String, eigene: bool, tx: mpsc::Sender<Result<String, u8>>) {
        // Neue Browser nur bei offener Anzeige zulassen.
        let Some(vi) = self.br_vi(&hash) else { self.nach_vorn(); let _ = tx.send(Err(browser::E_NOT_OPENED)); return };
        let base = format!("Cardfold {browser_name} ({})", self.st.device_name());
        let mut id = base.clone();
        let mut n = 2;
        while self.vaults[vi].v.meta_text(&format!("{}{id}", browser::ASSOC_PREFIX)).is_some() { id = format!("{base} {n}"); n += 1; }
        let vault = self.vaults[vi].v.name();
        let text = self.tf(if eigene { "browserAssocOwnText" } else { "browserAssocText" }, &[("browser", &browser_name), ("vault", &vault), ("name", &id)]);
        self.br_ask("browserAssocTitle", text, "browserAssocOk", BrAsk::Associate { hash, id, key, tx });
    }

    /// Antwort aus dem Bestätigungsdialog.
    pub(crate) fn br_confirmed(&mut self, b: BrAsk) { self.mit_ruhenden(|a| a.br_confirmed_(b)) }

    fn br_confirmed_(&mut self, a: BrAsk) {
        match a {
            BrAsk::Associate { hash, id, key, tx } => {
                let Some(vi) = self.br_vi(&hash) else { let _ = tx.send(Err(browser::E_NOT_OPENED)); return };
                let v = &mut self.vaults[vi].v;
                v.set_meta_text(&format!("{}{id}", browser::ASSOC_PREFIX), Some(key));
                v.set_meta_text(&format!("{}{id}", browser::CREATED_PREFIX), Some(chrono::Local::now().format("%d.%m.%Y").to_string()));
                let r = v.save();
                let ok = self.after_change(vi, r);
                // Erst den Stand, dann die Antwort: Die Erweiterung prüft die Verknüpfung sofort nach.
                { let mut k = KENNUNGEN.lock().unwrap(); k.retain(|k| *k != id); k.insert(0, id.clone()); }
                self.br_stand();
                let _ = tx.send(if ok { Ok(id.clone()) } else { Err(browser::E_ASSOCIATION) });
                if ok { self.snack(self.tf("browserAssocDone", &[("name", &id)]), None); }
            }
            BrAsk::Update { hash, uuid, login, password, tx } => {
                let _ = tx.send(self.br_aendern(&hash, &uuid, |alle, e, geaendert| {
                    // Steht im Feld nur ein KeePass-Feldverweis, ändert sich wie bei KeePassXC das Original; der Verweis bleibt.
                    if !login.is_empty() && crate::verweise::feld(alle, e, "UserName") != login { crate::verweise::setzen(alle, e, "UserName", &login, geaendert); }
                    crate::verweise::setzen(alle, e, "Password", &password, geaendert);
                }));
            }
            BrAsk::Adresse { hash, uuid, url, tx } => {
                let r = self.br_aendern(&hash, &uuid, |_, e, geaendert| {
                    let k = if e.get("URL").is_none() { "URL".to_string() } else { crate::adressen::freies_feld(|k| e.get(k).is_some()) };
                    geaendert[0].set(&k, &url);
                });
                let _ = tx.send(r.map(|()| serde_json::json!({})));
            }
            BrAsk::Fremd { uuid, ursprung, merken, m, tx } => {
                // Öffentliche unverschlüsselte Seite: jedes Mal fragen, also nichts merken.
                let offen = !browser_eigen::sicher(&ursprung) && !crate::adressen::eigenes_netz(&ursprung);
                if let Some(vi) = merken.and_then(|h| self.br_vi(&h)) {
                    let v = &mut self.vaults[vi].v;
                    v.set_meta_text(&format!("{HTTP_OK}{ursprung}"), Some("1".into()));
                    let r = v.save();
                    self.after_change(vi, r);
                }
                if !offen { ERLAUBT.lock().unwrap().push((uuid, ursprung, Instant::now() + Duration::from_secs(600))); }
                self.br_antworten(BrAsk::Fremd { uuid: String::new(), ursprung: String::new(), merken: None, m, tx });
            }
        }
    }

    /// Schon erlaubt: Werte ohne Rückfrage, ohne die Erlaubnis zu verlängern.
    fn br_antworten(&mut self, a: BrAsk) {
        let BrAsk::Fremd { m, tx, .. } = a else { return };
        let b: Vec<Bestand> = self.vaults.iter().map(|o| Bestand { live: &o.live, archiv: Default::default() }).collect();
        let _ = tx.send(browser_eigen::werte(&b, &m, true));
    }

    /// Eintrag ändern und speichern; `tun` bekommt alle Einträge, den alten Stand und die Liste der zu speichernden.
    fn br_aendern(&mut self, hash: &str, uuid: &str, tun: impl FnOnce(&[Entry], &Entry, &mut Vec<Entry>)) -> Result<(), u8> {
        let vi = self.br_vi(hash).ok_or(browser::E_NOT_OPENED)?;
        let alle = &self.vaults[vi].live;
        let e = alle.iter().find(|e| e.uuid == uuid).cloned().ok_or(browser::E_NO_UUID)?;
        let mut geaendert = vec![e.clone()];
        tun(alle, &e, &mut geaendert);
        let jetzt = chrono::Utc::now().naive_utc();
        for x in &mut geaendert { x.modified = jetzt; }
        let r = geaendert.iter().try_for_each(|x| self.vaults[vi].v.upsert(x));
        if !self.after_change(vi, r) { return Err(browser::E_CANCELLED); }
        self.snack(self.tf("browserSaved", &[("title", &e.title)]), None);
        Ok(())
    }

    /// Anfrage der eigenen Erweiterung (src/browser_eigen.rs).
    pub(crate) fn br_eigen(&mut self, action: &str, keys: &[(String, String)], m: &Value, tx: mpsc::Sender<Result<Value, u8>>) { self.mit_ruhenden(|a| a.br_eigen_(action, keys, m, tx)) }

    fn br_eigen_(&mut self, action: &str, keys: &[(String, String)], m: &Value, tx: mpsc::Sender<Result<Value, u8>>) {
        let vis = self.br_vaults(keys);
        if vis.is_empty() { let _ = tx.send(Err(if self.vaults.is_empty() { browser::E_NOT_OPENED } else { browser::E_ASSOCIATION })); return; }
        let text = |k: &str| m.get(k).and_then(Value::as_str).unwrap_or("");
        let offen = !browser_eigen::sicher(text("url"));
        if matches!(action, "cardfold-adresse" | "cardfold-fremd") || (action == "cardfold-werte" && offen) {
            let ziel = browser::hex_to_b64(text("uuid")).and_then(|u| vis.iter().find_map(|&vi| self.vaults[vi].entry(&u).map(|e| (vi, u.clone(), e.title.clone()))));
            let Some((vi, uuid, titel)) = ziel else { let _ = tx.send(Err(browser::E_NO_UUID)); return };
            let (Some(ursprung), Some(url)) = (browser_eigen::ursprung(text("url")), browser_eigen::adresse(text("url"), text("seite"))) else { let _ = tx.send(Err(browser::E_NO_URL)); return };
            // Wer dem Ausfüllen hier gerade zugestimmt hat, wird nicht noch einmal gefragt.
            let schon = erlaubt(&uuid, &ursprung);
            if action == "cardfold-adresse" {
                let frage = self.tf("browserAddressText", &[("title", &titel), ("url", &url)]);
                let a = BrAsk::Adresse { hash: tresor_hash(&self.vaults[vi]), uuid, url, tx };
                if schon { self.br_confirmed(a) } else { self.br_ask("browserAddressTitle", frage, "browserAddressOk", a) }
                return;
            }
            let live = &self.vaults[vi].live;
            let passt = live.iter().find(|e| e.uuid == uuid).is_some_and(|e| crate::adressen::treffer(live, e, text("url")) > 0);
            let netz = offen && passt && crate::adressen::eigenes_netz(text("url"));
            let gemerkt = self.vaults[vi].v.meta_text(&format!("{HTTP_OK}{ursprung}")).is_some_and(|w| !w.is_empty());
            let schon = schon || !browser_eigen::fragen(text("url"), passt, gemerkt);
            let eigene = live.iter().find(|e| e.uuid == uuid).and_then(|e| crate::adressen::adressen(live, e).into_iter().next()).map(|a| crate::import::host_of(&a)).unwrap_or_default();
            let werte = [("title", titel.as_str()), ("address", eigene.as_str()), ("url", ursprung.as_str())];
            let warnung = self.tf("browserHttpText", &werte);
            let frage = if !passt {
                let t = self.tf(if eigene.is_empty() { "browserForeignNone" } else { "browserForeignText" }, &werte);
                if offen { format!("{warnung}\n\n{t}") } else { t }
            } else { format!("{warnung}\n\n{}", self.tf(if netz { "browserHttpOwn" } else { "browserHttpPublic" }, &werte)) };
            let merken = (netz && !schon).then(|| tresor_hash(&self.vaults[vi]));
            let a = BrAsk::Fremd { uuid, ursprung, merken, m: m.clone(), tx };
            if schon { self.br_antworten(a) } else { self.br_ask(if offen { "browserHttpTitle" } else { "browserForeignTitle" }, frage, "browserForeignOk", a) }
            return;
        }
        let b: Vec<Bestand> = vis.iter().map(|&vi| Bestand { live: &self.vaults[vi].live, archiv: self.archive_folders(vi) }).collect();
        let _ = tx.send(browser_eigen::beantworten(&b, action, m));
    }

    pub(crate) fn br_logins(&mut self, keys: &[(String, String)], url: &str) -> Result<Vec<Login>, u8> { self.mit_ruhenden(|a| a.br_logins_(keys, url)) }

    fn br_logins_(&mut self, keys: &[(String, String)], url: &str) -> Result<Vec<Login>, u8> {
        if self.vaults.is_empty() { return Err(browser::E_NOT_OPENED); }
        let vis = self.br_vaults(keys);
        if vis.is_empty() { return Err(browser::E_ASSOCIATION); }
        // (Archiv, Übereinstimmung, Anmeldung)
        let mut hits: Vec<(bool, u8, Login)> = vec![];
        for vi in vis {
            let folders: std::collections::HashMap<String, String> = self.vaults[vi].v.folders().into_iter().map(|f| (f.uuid, f.name)).collect();
            let archiv = self.archive_folders(vi);
            let alle = &self.vaults[vi].live;
            for e in alle {
                // KeePass-Feldverweise ({REF:…}) und Platzhalter: der Browser bekommt die aufgelösten Werte.
                let f = |k: &str| crate::verweise::feld(alle, e, k);
                let totp = crate::totp::from_values(&e.values).map(|t| t.code()).unwrap_or_default();
                if e.get("Password").is_none() && totp.is_empty() { continue; }
                let score = crate::adressen::treffer_streng(alle, e, url);
                if score == 0 { continue; }
                hits.push((archiv.contains(&e.folder), score, Login { uuid: browser::b64_to_hex(&e.uuid), name: f("Title"), login: f("UserName"),
                           password: f("Password"), group: folders.get(&e.folder).cloned().unwrap_or_default(), totp, felder: browser_eigen::kph(alle, e) }));
            }
        }
        // Archivierte nur, wenn es sonst nichts gibt; genaue Treffer vor bloß „gleicher Domain“.
        let aktuell = hits.iter().any(|h| !h.0);
        hits.retain(|h| !h.0 || !aktuell);
        let best = hits.iter().map(|h| h.1).max().unwrap_or(0);
        let mut out: Vec<Login> = hits.into_iter().filter(|h| h.1 == best).map(|h| h.2).collect();
        out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        Ok(out)
    }

    pub(crate) fn br_set_login(&mut self, keys: &[(String, String)], l: SetLogin, tx: mpsc::Sender<Result<(), u8>>) { self.mit_ruhenden(|a| a.br_set_login_(keys, l, tx)) }

    fn br_set_login_(&mut self, keys: &[(String, String)], l: SetLogin, tx: mpsc::Sender<Result<(), u8>>) {
        if self.vaults.is_empty() { let _ = tx.send(Err(browser::E_NOT_OPENED)); return; }
        let vis = self.br_vaults(keys);
        let Some(&vi) = vis.first() else { let _ = tx.send(Err(browser::E_ASSOCIATION)); return };
        if !l.uuid.is_empty() {
            let ziel = browser::hex_to_b64(&l.uuid).and_then(|u| vis.iter().find_map(|&vi| self.vaults[vi].entry(&u).cloned().map(|e| (vi, e))));
            let Some((vi, e)) = ziel else { let _ = tx.send(Err(browser::E_NO_UUID)); return };
            let bisher = crate::verweise::feld(&self.vaults[vi].live, &e, "UserName");
            let ordner = self.vaults[vi].v.folders().into_iter().find(|f| f.uuid == e.folder).map(|f| f.name).unwrap_or_default();
            let login = if anzeigename(&l.login, &ordner, &bisher) { String::new() } else { l.login };
            let text = self.tf("browserUpdateText", &[("title", &e.title), ("user", if login.is_empty() { &bisher } else { &login })]);
            let hash = tresor_hash(&self.vaults[vi]);
            self.br_ask("browserUpdateTitle", text, "browserUpdateOk", BrAsk::Update { hash, uuid: e.uuid, login, password: l.password, tx });
            return;
        }
        // Schon da (etwa zwei Erweiterungen zugleich aktiv oder doppelt geklickt): nicht noch einmal anlegen.
        let alle = &self.vaults[vi].live;
        if alle.iter().any(|e| crate::adressen::treffer(alle, e, &l.url) > 0 && crate::verweise::feld(alle, e, "UserName") == l.login && crate::verweise::feld(alle, e, "Password") == l.password) {
            // In der Datei muss sie aber stehen: einen früher misslungenen Schreibversuch jetzt nachholen.
            let r = self.vaults[vi].v.save_if_dirty();
            let ok = r.is_ok() || self.after_change(vi, r);
            let _ = tx.send(if ok { Ok(()) } else { Err(browser::E_CANCELLED) });
            return;
        }
        // Neue Anmeldung: in der Erweiterung schon bestätigt, also ohne zweite Rückfrage anlegen.
        let mut e = self.vaults[vi].v.new_entry("login");
        let host = crate::import::host_of(&l.url);
        e.title = if host.is_empty() { l.url.clone() } else { host };
        e.set("URL", &l.url);
        e.set("UserName", &l.login);
        e.set("Password", &l.password);
        if let Some(f) = browser::hex_to_b64(&l.group_uuid).filter(|f| self.vaults[vi].v.folders().iter().any(|x| x.uuid == *f)) { e.folder = f; }
        let r = self.vaults[vi].v.upsert(&e);
        let ok = self.after_change(vi, r);
        let _ = tx.send(if ok { Ok(()) } else { Err(browser::E_CANCELLED) });
        if ok && !self.ruht(vi) { self.snack(self.tf("browserSaved", &[("title", &e.title)]), None); }
    }

    fn br_target(&self, keys: &[(String, String)]) -> Option<usize> {
        if self.vaults.is_empty() { return None; }
        Some(self.br_vaults(keys).first().copied().unwrap_or(0))
    }

    pub(crate) fn br_groups(&mut self, keys: &[(String, String)]) -> Result<GroupNode, u8> { self.mit_ruhenden(|a| a.br_groups_(keys)) }

    fn br_groups_(&mut self, keys: &[(String, String)]) -> Result<GroupNode, u8> {
        let vi = self.br_target(keys).ok_or(browser::E_NOT_OPENED)?;
        let folders = self.vaults[vi].v.folders();
        fn kids(all: &[crate::vault::Folder], parent: &str) -> Vec<GroupNode> {
            all.iter().filter(|f| f.parent == parent).map(|f| GroupNode { name: f.name.clone(), uuid: browser::b64_to_hex(&f.uuid), children: kids(all, &f.uuid) }).collect()
        }
        Ok(GroupNode { name: self.vaults[vi].v.name(), uuid: self.vaults[vi].v.root_hex(), children: kids(&folders, "") })
    }

    pub(crate) fn br_create_group(&mut self, keys: &[(String, String)], path: &str) -> Result<(String, String), u8> { self.mit_ruhenden(|a| a.br_create_group_(keys, path)) }

    fn br_create_group_(&mut self, keys: &[(String, String)], path: &str) -> Result<(String, String), u8> {
        let vi = self.br_target(keys).ok_or(browser::E_NOT_OPENED)?;
        let mut parent = String::new();
        let mut last = String::new();
        for name in path.split('/').map(str::trim).filter(|n| !n.is_empty()) {
            let found = self.vaults[vi].v.folders().into_iter().find(|f| f.parent == parent && f.name.eq_ignore_ascii_case(name)).map(|f| f.uuid);
            parent = match found { Some(u) => u, None => self.vaults[vi].v.create_folder(name, &parent, "", None).map_err(|_| browser::E_CREATE_GROUP)? };
            last = name.to_string();
        }
        let r = self.vaults[vi].v.save_if_dirty();
        if last.is_empty() || !self.after_change(vi, r) { return Err(browser::E_CREATE_GROUP); }
        Ok((last, browser::b64_to_hex(&parent)))
    }

    /// Schalter in den Einstellungen.
    pub(crate) fn br_toggle(&mut self, on: bool) {
        let r = if on { register(true).and_then(|_| start()) } else { stop(); unregister() };
        match r {
            Ok(()) => {
                self.st.browser = on;
                self.st.save();
                self.snack(self.t(if on { "browserOn" } else { "browserOff" }), None);
            }
            Err(e) => {
                if on { stop(); let _ = unregister(); }
                self.snack(self.tf("browserFailed", &[("error", &e)]), None);
            }
        }
        self.w().set_st_browser(self.st.browser);
        self.w().set_browser_status(ss(self.br_status()));
    }

    pub(crate) fn br_status(&self) -> String {
        if !self.st.browser { return self.t("browserHint"); }
        if running() { self.t("browserActive") } else { self.t("browserInactive") }
    }

    /// Beim Programmstart: Anschluss wieder aufnehmen, falls eingeschaltet.
    pub(crate) fn br_startup(&mut self) {
        if self.st.browser {
            if let Err(e) = start() { self.snack(self.tf("browserFailed", &[("error", &e)]), None); }
            if let Some(srv) = SERVER.lock().unwrap().clone() { std::thread::spawn(move || heilen(&srv)); }
        }
        self.w().set_st_browser(self.st.browser);
        self.w().set_browser_status(ss(self.br_status()));
    }
}

/// KeePassXC-Browser schickt beim Ändern manchmal den Anzeigenamen „[Ordner] Benutzer“ statt des Benutzers zurück.
fn anzeigename(login: &str, ordner: &str, bisher: &str) -> bool { login == bisher || login == format!("[{ordner}] {bisher}") || login == format!("[] {bisher}") }

#[cfg(test)]
mod tests {
    use super::*;

    /// Ändert sich etwas, das eine offene Seite angezeigt bekommt, erfahren es die Browser (`br_stand`); eine Notiz zählt nicht.
    #[test]
    fn geaendertes_passwort_wird_gemeldet() {
        let p = std::env::temp_dir().join(format!("cardfold-stand-{}.kdbx", std::process::id()));
        let mut v = crate::vault::Vault::create(&p, "nur-zum-testen-1", "Stand").unwrap();
        let mut e = v.new_entry("login");
        for (k, x) in [("URL", "https://example.com"), ("UserName", "erika"), ("Password", "alt")] { e.set(k, x); }
        let vorher = inhalt(std::slice::from_ref(&e));
        for (k, x, meldet) in [("Notes", "neu", false), ("Password", "neu", true), ("UserName", "max", true), ("URL", "https://example.org", true)] {
            let mut n = e.clone();
            n.set(k, x);
            assert_eq!(inhalt(&[n]) != vorher, meldet, "{k}");
        }
        let _ = std::fs::remove_file(&p);
    }

    /// Schweigt der Browser länger als die Anmeldefrist, bleibt die Verbindung und antwortet danach noch.
    #[test]
    fn ruhende_verbindung_bleibt() {
        use crate::browser_schluessel::nachweis;
        let frist = Duration::from_millis(400);
        let l = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let srv = Arc::new(Server { token: "probe".into(), port: l.local_addr().unwrap().port(), stop: AtomicBool::new(false), conns: Mutex::new(vec![]), geprueft: Mutex::new(Instant::now()) });
        let mut s = TcpStream::connect(l.local_addr().unwrap()).unwrap();
        let (c, _) = l.accept().unwrap();
        let s2 = srv.clone();
        std::thread::spawn(move || connection(c, s2, frist));
        let schreibe = |s: &mut TcpStream, v: Value| browser::write_frame(s, v.to_string().as_bytes()).unwrap();
        schreibe(&mut s, serde_json::json!({"browser": "Probe", "eigene": true, "frage": "f", "nachweis": nachweis("probe", "f", "vermittler")}));
        assert!(browser::read_frame(&mut s).unwrap().is_some(), "Anmeldung abgelehnt");
        std::thread::sleep(frist * 4);
        assert_eq!(srv.conns.lock().unwrap().len(), 1, "ruhende Verbindung getrennt");
        let b64 = |n: usize| base64::Engine::encode(&base64::engine::general_purpose::STANDARD, vec![7u8; n]);
        schreibe(&mut s, serde_json::json!({"action": "change-public-keys", "publicKey": b64(32), "nonce": b64(24), "clientID": "ruhe"}));
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let a: Value = serde_json::from_slice(&browser::read_frame(&mut s).unwrap().expect("getrennt")).unwrap();
        assert_eq!(a["success"], "true");
    }

    /// Ein Code, der beim Ausfüllen schon abgelaufen wäre, wird nicht geschickt, sondern der nächste.
    #[test]
    fn knapper_code_wartet_auf_den_naechsten() {
        for (rest, codes, wartet) in [(30, 1, None), (CODE_KNAPP, 1, None), (CODE_KNAPP - 1, 2, Some(CODE_KNAPP - 1)), (0, 2, Some(0))] {
            let (n, w) = (std::cell::Cell::new(0), std::cell::Cell::new(None));
            let r = frisch::<_, ()>(|| { n.set(n.get() + 1); Ok((n.get(), if n.get() == 1 { rest } else { 30 })) }, |r| Some(r.1), |d| w.set(Some(d.as_secs())));
            assert_eq!((r.unwrap().0, w.get()), (codes, wartet), "Rest {rest} s");
        }
        assert_eq!(frisch(|| Err::<(), _>(7), |_| Some(0), |_| panic!("wartet trotz Fehler")), Err(7));
        assert_eq!(frisch(|| Ok::<_, ()>(5), |_| None, |_| panic!("wartet ohne Code")), Ok(5));
    }

    /// Eintrag unter Linux: anlegen, fremde sichern und zurückgeben, heilen.
    #[test]
    fn beschreibungsdateien() {
        let d = std::env::temp_dir().join(format!("cardfold-dateien-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let o = dateien::Orte { heim: d.join("heim"), config: d.join("heim/.config"), sicherung: d.join("vorher") };
        let lege = |p: PathBuf, t: &str| { std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(&p, t).unwrap(); p };
        let wir = lege(d.join("usr/cardfold-browser"), "x");
        let kpxc = lege(d.join("usr/keepassxc-proxy"), "x");
        let (ff, cr) = (o.heim.join(".mozilla/native-messaging-hosts"), o.config.join("chromium/NativeMessagingHosts"));
        let (alt, eigen) = (format!("{}.json", browser::HOST_NAME), format!("{}.json", browser::HOST_EIGEN));
        let fremd = beschreibung(browser::HOST_NAME, "chrome", &kpxc).to_string();
        lege(cr.join(&alt), &fremd);
        // Selbstheilung lässt Fremdes stehen und füllt nur freie Plätze.
        o.eintragen(&wir, false, true).unwrap();
        assert_eq!(std::fs::read_to_string(cr.join(&alt)).unwrap(), fremd);
        assert!([ff.join(&alt), ff.join(&eigen), cr.join(&eigen)].iter().all(|p| ziel(p).as_ref() == Some(&wir)));
        assert!(!o.config.join("google-chrome").exists() && !o.sicherung.exists());
        let m: Value = serde_json::from_str(&std::fs::read_to_string(ff.join(&eigen)).unwrap()).unwrap();
        assert_eq!((&m["name"], &m["allowed_extensions"][0]), (&browser::HOST_EIGEN.into(), &"cardfold@physikalis.de".into()));
        // Schalter: übernimmt auch den fremden Platz, zweimal Einschalten behält die Sicherung.
        for _ in 0..2 { o.eintragen(&wir, true, true).unwrap(); }
        assert_eq!(ziel(&cr.join(&alt)).as_ref(), Some(&wir));
        // Gelöschte und verwaiste Dateien kommen wieder.
        std::fs::remove_file(ff.join(&alt)).unwrap();
        lege(ff.join(&eigen), &beschreibung(browser::HOST_EIGEN, "firefox", &d.join("weg/cardfold-browser")).to_string());
        o.eintragen(&wir, false, true).unwrap();
        assert!([ff.join(&alt), ff.join(&eigen)].iter().all(|p| ziel(p).as_ref() == Some(&wir)));
        o.austragen(&wir).unwrap();
        assert_eq!(std::fs::read_to_string(cr.join(&alt)).unwrap(), fremd);
        assert!(!cr.join(&eigen).exists() && !o.heim.join(".mozilla").exists() && !o.sicherung.exists());
        // Was inzwischen einem anderen gehört, bleibt beim Ausschalten.
        o.eintragen(&wir, true, true).unwrap();
        lege(ff.join(&alt), &fremd);
        o.austragen(&wir).unwrap();
        assert_eq!(std::fs::read_to_string(ff.join(&alt)).unwrap(), fremd);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn elternschluessel_bis_unter_software() {
        let p: Vec<&str> = parents(r"HKCU\Software\Chromium\NativeMessagingHosts\org.keepassxc.keepassxc_browser").collect();
        assert_eq!(p, [r"HKCU\Software\Chromium\NativeMessagingHosts", r"HKCU\Software\Chromium"]);
    }

    #[cfg(windows)]
    #[test]
    fn registry_plaetze() {
        let k: Vec<String> = reg::plaetze().into_iter().map(|p| p.key).collect();
        assert_eq!(k.len(), 8);
        // Nummern der vorhandenen Sicherungen dürfen sich nicht verschieben.
        assert_eq!(k[0], r"HKCU\Software\Mozilla\NativeMessagingHosts\org.keepassxc.keepassxc_browser");
        assert_eq!(k[3], r"HKCU\Software\Microsoft\Edge\NativeMessagingHosts\org.keepassxc.keepassxc_browser");
        assert_eq!(k[4], r"HKCU\Software\Mozilla\NativeMessagingHosts\de.physikalis.cardfold");
    }

    #[test]
    fn eintrag_beurteilen() {
        let d = std::env::temp_dir().join(format!("cardfold-eintrag-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let lege = |ordner: &str, programm: &str, daneben: Option<&str>| {
            let o = d.join(ordner);
            std::fs::create_dir_all(&o).unwrap();
            let p = o.join(programm);
            std::fs::write(&p, "x").unwrap();
            if let Some(n) = daneben { std::fs::write(o.join(n), "x").unwrap(); }
            let m = o.join("m.json");
            std::fs::write(&m, beschreibung(browser::HOST_NAME, "firefox", &p).to_string()).unwrap();
            (m, p)
        };
        let (m, p) = lege("eigen", "cardfold-browser.exe", Some("unins000.exe"));
        let b = |wert: &std::path::Path, inst: bool| beurteilen(Some(&wert.display().to_string()), &m, &p, inst);
        assert_eq!(beurteilen(None, &m, &p, true), Eintrag::Frei);
        assert_eq!(b(&m, true), Eintrag::Eigener);
        assert_eq!(b(&d.join("weg.json"), false), Eintrag::Verwaist);
        let (tragbar, _) = lege("tragbar", "cardfold-browser.exe", Some("cardfold.ini"));
        assert_eq!((b(&tragbar, true), b(&tragbar, false)), (Eintrag::Verwaist, Eintrag::Fremd));
        let (kpxc, kp) = lege("kpxc", "keepassxc-proxy.exe", None);
        assert_eq!(b(&kpxc, true), Eintrag::Fremd);
        std::fs::remove_file(kp).unwrap();
        assert_eq!(b(&kpxc, true), Eintrag::Verwaist);
        let (zweite, _) = lege("zweite", "cardfold-browser.exe", Some("unins000.exe"));
        assert_eq!(b(&zweite, true), Eintrag::Fremd);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn anzeigename_ist_keine_aenderung() {
        assert!(anzeigename("[Bank] erika", "Bank", "erika") && anzeigename("[] erika", "", "erika") && anzeigename("erika", "Bank", "erika"));
        assert!(!anzeigename("[Bank] max", "Bank", "erika") && !anzeigename("max", "", "erika"));
    }
}
