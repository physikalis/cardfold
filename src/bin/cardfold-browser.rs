//! Vermittler für den Browser-Anschluss (Native Messaging). Der Browser startet dieses Programm, sobald die
//! Erweiterung „KeePassXC-Browser“ Cardfold sucht. Es reicht jede Nachricht an das laufende Cardfold weiter
//! (nur über 127.0.0.1, mit Zugangsschlüssel aus %APPDATA%\Cardfold\browser.json) und gibt die Antworten zurück.
//!
//! Die Erweiterung tauscht ihre Schlüssel nur einmal und gibt nach „nicht verbunden“ ganz auf. Deshalb gehört der
//! Schlüsseltausch hierher und nicht ins Cardfold-Fenster: Startet Cardfold später oder neu, meldet sich der Vermittler
//! von selbst dort an und übergibt die Schlüssel. Bis dahin gilt der Tresor für die Erweiterung als gesperrt.

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[path = "../browser_schluessel.rs"]
mod browser_schluessel;
#[path = "../datenort.rs"]
mod datenort;
use browser_schluessel::Schluessel;

fn read_frame(r: &mut impl Read) -> Option<Vec<u8>> {
    let mut len = [0u8; 4];
    r.read_exact(&mut len).ok()?;
    let n = u32::from_le_bytes(len) as usize;
    if n > 4 * 1024 * 1024 { return None; }
    let mut buf = vec![0u8; n];
    r.read_exact(&mut buf).ok()?;
    Some(buf)
}

fn write_frame(w: &mut impl Write, data: &[u8]) -> std::io::Result<()> {
    w.write_all(&(data.len() as u32).to_le_bytes())?;
    w.write_all(data)?;
    w.flush()
}

fn port_file() -> PathBuf { datenort::config_dir().join("browser.json") }

/// Welcher Browser? Firefox übergibt den Pfad der Beschreibungsdatei, Chrome-artige die Herkunft der Erweiterung.
fn browser_name() -> String {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let all = args.join(" ").to_lowercase();
    // pdffhmdngciaglkoonimfcmckehcpafo = KeePassXC-Browser aus dem Edge-Add-on-Store, oboonakemofpalcgghocfoadofidjkkk = Chrome Web Store
    if all.contains("chrome-extension://pdffhmdngciaglkoonimfcmckehcpafo") { "Edge".into() }
    else if all.contains("chrome-extension://") { "Chrome".into() }
    else if all.contains("firefox") || all.contains("keepassxc-browser@keepassxc.org") || all.contains(".json") { "Firefox".into() }
    else { "Browser".into() }
}

fn send_out(data: &[u8]) {
    if write_frame(&mut std::io::stdout().lock(), data).is_err() { std::process::exit(0); }
}

#[derive(Default)]
struct Zustand {
    conn: Option<TcpStream>,
    schluessel: Option<Schluessel>,
    /// Inhalt der Portdatei beim letzten Fehlschlag: denselben (veralteten) Port nicht bei jeder Nachricht neu versuchen.
    vergeblich: String,
}

/// Verbindung aufbauen und beide Seiten prüfen; ohne Sperre, denn ein toter Port antwortet unter Windows erst nach Sekunden.
fn anmelden(browser: &str, info: &str) -> Option<TcpStream> {
    let v: Value = serde_json::from_str(info).ok()?;
    let (port, token) = (v["port"].as_u64()?, v["token"].as_str()?);
    let mut s = TcpStream::connect_timeout(&([127, 0, 0, 1], u16::try_from(port).ok()?).into(), Duration::from_secs(2)).ok()?;
    let _ = s.set_nodelay(true);
    let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
    let mut n = [0u8; 24];
    getrandom::fill(&mut n).ok()?;
    let frage: String = n.iter().map(|b| format!("{b:02x}")).collect();
    let hallo = json!({"browser": browser, "frage": frage, "nachweis": browser_schluessel::nachweis(token, &frage, "vermittler")});
    write_frame(&mut s, hallo.to_string().as_bytes()).ok()?;
    // Erst wenn Cardfold sich ausweist, bekommt es die Schlüssel der Erweiterung.
    let a: Value = serde_json::from_slice(&read_frame(&mut s)?).ok()?;
    if !browser_schluessel::gleich(a["nachweis"].as_str()?, &browser_schluessel::nachweis(token, &frage, "cardfold")) { return None; }
    let _ = s.set_read_timeout(None);
    Some(s)
}

/// true = jetzt neu verbunden.
fn verbinden(browser: &str, z: &Arc<Mutex<Zustand>>, auch_vergeblich: bool) -> bool {
    let Ok(info) = std::fs::read_to_string(port_file()) else { return false };
    { let g = z.lock().unwrap(); if g.conn.is_some() || (!auch_vergeblich && g.vergeblich == info) { return false; } }
    let neu = anmelden(browser, &info);
    let mut g = z.lock().unwrap();
    if g.conn.is_some() { return false; }
    let Some(mut s) = neu else { g.vergeblich = info; return false };
    if let Some(k) = &g.schluessel { if write_frame(&mut s, k.uebergabe().to_string().as_bytes()).is_err() { return false; } }
    let Ok(mut r) = s.try_clone() else { return false };
    g.vergeblich.clear();
    g.conn = Some(s);
    let z = z.clone();
    std::thread::spawn(move || {
        while let Some(f) = read_frame(&mut r) { send_out(&f); }
        // Cardfold beendet: Erweiterung soll ihre Anmeldungen vergessen.
        z.lock().unwrap().conn = None;
        send_out(br#"{"action":"database-locked"}"#);
    });
    true
}

/// Weiterreichen; false = keine Verbindung.
fn weiter(z: &Mutex<Zustand>, daten: &[u8]) -> bool {
    let mut g = z.lock().unwrap();
    let Some(s) = g.conn.as_mut() else { return false };
    if write_frame(s, daten).is_ok() { return true; }
    g.conn = None;
    false
}

fn main() {
    let browser = browser_name();
    let z = Arc::new(Mutex::new(Zustand::default()));
    {
        let (browser, z) = (browser.clone(), z.clone());
        std::thread::spawn(move || for n in 1u32.. {
            std::thread::sleep(Duration::from_secs(1));
            // Cardfold ist (wieder) da: Die Erweiterung fragt daraufhin selbst nach, ob der Tresor offen ist.
            if verbinden(&browser, &z, n % 20 == 0) { send_out(br#"{"action":"database-unlocked"}"#); }
        });
    }
    let mut stdin = std::io::stdin().lock();
    while let Some(msg) = read_frame(&mut stdin) {
        let v: Value = serde_json::from_slice(&msg).unwrap_or_default();
        let action = v["action"].as_str().unwrap_or("");
        if action == "change-public-keys" {
            if let Some((k, antwort)) = browser_schluessel::tausch(&v) {
                let u = k.uebergabe().to_string();
                z.lock().unwrap().schluessel = Some(k);
                weiter(&z, u.as_bytes());
                send_out(antwort.to_string().as_bytes());
                continue;
            }
        }
        if weiter(&z, &msg) { continue; }
        verbinden(&browser, &z, false);
        if weiter(&z, &msg) { continue; }
        // „Tresor geschlossen“ statt „nicht verbunden“: Danach würde die Erweiterung nie wieder nachfragen.
        let err = json!({"action": action, "errorCode": "1", "error": "Cardfold läuft nicht oder der Browser-Anschluss ist aus."});
        send_out(err.to_string().as_bytes());
    }
}
